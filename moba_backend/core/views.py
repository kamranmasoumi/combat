import hmac
import json
import logging
import re
import secrets
from datetime import timedelta
from typing import Optional

from django.conf import settings
from django.core.cache import cache
from django.core.exceptions import ValidationError
from django.core.validators import validate_email
from django.db import transaction
from django.db.models import Q
from django.http import HttpRequest, JsonResponse
from django.utils import timezone
from django.views.decorators.csrf import csrf_exempt
from django.views.decorators.http import require_GET, require_POST

from .consumers import (
    abandon_active_matches_for_player,
    issue_spectator_ticket_for_room,
    list_live_matches_for_watch,
    broadcast_coordinator_state_sync,
    build_coordinator_status_payload,
    build_friends_payload_for_player,
    get_player_presence_snapshot,
    push_social_event_to_user_sync,
    disconnect_active_match_for_player,
    get_active_match_for_player,
    reconnect_active_match_for_player,
    record_match_result_from_server,
    serialize_patch_summary,
    update_player_connection_state_from_server,
)
from .models import (
    ClientPatchRelease,
    Friendship,
    GameCoordinatorConfig,
    GameMatchRoom,
    MatchParticipant,
    OtpVerification,
    Player,
    PlayerSessionToken,
)
from .tasks import send_otp_email_task

logger = logging.getLogger(__name__)


def _get_client_ip(request: HttpRequest) -> str:
    forwarded_for = str(request.META.get("HTTP_X_FORWARDED_FOR", "") or "").split(",")[0].strip()
    if forwarded_for:
        return forwarded_for
    return str(request.META.get("REMOTE_ADDR", "") or "").strip()


def _is_internal_webhook_authorized(request: HttpRequest) -> bool:
    configured_secret = str(getattr(settings, "INTERNAL_WEBHOOK_SECRET", "") or "").strip()
    provided = str(request.headers.get("X-Internal-Secret", "") or "").strip()
    if configured_secret and provided and hmac.compare_digest(provided, configured_secret):
        return True
    remote_addr = str(request.META.get("REMOTE_ADDR", "") or "").strip()
    game_host = str(getattr(settings, "GAME_SERVER_HOST", "") or "").strip()
    allowed_ips = {"127.0.0.1", "::1", "localhost"}
    if game_host:
        allowed_ips.add(game_host)
    if remote_addr in allowed_ips:
        return True
    forwarded_for = str(request.META.get("HTTP_X_FORWARDED_FOR", "") or "").split(",")[0].strip()
    return bool(forwarded_for and forwarded_for in allowed_ips)


def _parse_json_body(request: HttpRequest) -> dict:
    try:
        raw = request.body.decode("utf-8") if request.body else "{}"
        return json.loads(raw)
    except Exception:
        return {}


def _extract_bearer_token(request: HttpRequest) -> str:
    auth_header = request.headers.get("Authorization", "")
    if auth_header.startswith("Bearer "):
        return auth_header[7:].strip()
    return request.GET.get("token", "").strip()


def _resolve_authenticated_player(request: HttpRequest) -> Optional[Player]:
    token_str = _extract_bearer_token(request)
    if not token_str:
        return None
    token_obj = (
        PlayerSessionToken.objects.select_related("player")
        .filter(
            access_token=token_str,
            is_active=True,
            expires_at__gt=timezone.now(),
        )
        .first()
    )
    if not token_obj or token_obj.player.is_banned:
        return None
    return token_obj.player


USERNAME_REGEX = re.compile(r"^[A-Za-z][A-Za-z0-9_-]{2,23}$")


def _validate_username(username: str) -> Optional[str]:
    if len(username) < 3 or len(username) > 24:
        return "Username must be between 3 and 24 characters."
    if not USERNAME_REGEX.match(username):
        return "Username must start with a letter and use only letters, digits, _ or -."
    if Player.objects.filter(username__iexact=username).exists():
        return "This username is already taken."
    return None


def _increment_rate_limit(key: str, window_seconds: int) -> int:
    """افزایش امن شمارنده محدودیت نرخ در Redis Cache بدون از کار انداختن سرویس در صورت خطای کش."""
    try:
        if cache.add(key, 1, timeout=window_seconds):
            return 1
        return int(cache.incr(key))
    except Exception:
        logger.warning("Cache rate-limit check skipped for key=%s", key, exc_info=True)
        return 1


@csrf_exempt
@require_POST
def request_otp_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/auth/request-otp/
    پشتیبانی از دو حالت مجزای Login و Register همراه با اعتبارسنجی نام کاربری،
    محدودیت نرخ (Rate Limit) بر اساس IP و ایمیل، و ارسال غیرهمزمان OTP با Celery.
    """
    data = _parse_json_body(request)
    email = str(data.get("email", "")).strip().lower()
    mode = str(data.get("mode", "login")).strip().lower()
    username = str(data.get("username", "")).strip()

    try:
        validate_email(email)
    except ValidationError:
        return JsonResponse(
            {"error": "Please enter a valid email address."}, status=400
        )

    client_ip = _get_client_ip(request)
    ip_hourly_limit = int(getattr(settings, "OTP_IP_RATE_LIMIT_PER_HOUR", 20))
    email_hourly_limit = int(getattr(settings, "OTP_EMAIL_RATE_LIMIT_PER_HOUR", 6))

    if client_ip:
        ip_hits = _increment_rate_limit(f"otp:req:ip:{client_ip}", 3600)
        if ip_hits > ip_hourly_limit:
            return JsonResponse(
                {"error": "Too many OTP requests from your network. Please try again later."},
                status=429,
            )

    email_hits = _increment_rate_limit(f"otp:req:email:{email}", 3600)
    if email_hits > email_hourly_limit:
        return JsonResponse(
            {"error": "Too many OTP requests for this email. Please try again later."},
            status=429,
        )

    existing_player = Player.objects.filter(email=email).first()
    if mode == "register":
        if existing_player:
            return JsonResponse(
                {"error": "An account with this email already exists. Please use Log In."},
                status=400,
            )
        err = _validate_username(username)
        if err:
            return JsonResponse({"error": err}, status=400)
    else:
        mode = "login"
        if not existing_player:
            return JsonResponse(
                {"error": "No account found for this email. Please Register first."},
                status=404,
            )
        if existing_player.is_banned:
            return JsonResponse(
                {"error": "Your account has been suspended."}, status=403
            )
        username = ""

    cooldown_secs = int(getattr(settings, "OTP_COOLDOWN_SECS", 60))
    recent_cutoff = timezone.now() - timedelta(seconds=cooldown_secs)
    if OtpVerification.objects.filter(email=email, created_at__gt=recent_cutoff).exists():
        return JsonResponse(
            {"error": f"Please wait {cooldown_secs} seconds before requesting another OTP."},
            status=429,
        )

    ttl_minutes = int(getattr(settings, "OTP_TTL_MINUTES", 5))
    otp_code = f"{secrets.randbelow(900000) + 100000}"
    expires_at = timezone.now() + timedelta(minutes=ttl_minutes)

    with transaction.atomic():
        # باطل کردن کدهای قبلی استفاده‌نشده این ایمیل
        OtpVerification.objects.filter(email=email, is_used=False).update(is_used=True)
        otp_record = OtpVerification.objects.create(
            email=email,
            otp_code=otp_code,
            username=username,
            is_used=False,
            expires_at=expires_at,
        )

    display_username = username or (existing_player.username if existing_player else "")

    try:
        send_otp_email_task.delay(
            otp_id=otp_record.id,
            email=email,
            otp_code=otp_code,
            mode=mode,
            username=display_username,
            ttl_minutes=ttl_minutes,
            client_ip=client_ip,
        )
    except Exception:
        logger.exception("Failed to enqueue OTP email task for %s", email)
        OtpVerification.objects.filter(id=otp_record.id).update(is_used=True)
        return JsonResponse(
            {"error": "Unable to send OTP email right now. Please try again shortly."},
            status=503,
        )

    if settings.DEBUG:
        print(
            f"\n========================================\n"
            f"[AUTH OTP] Mode: {mode.upper()} | Email: {email} | Username: {display_username or '-'} | Code: {otp_code}\n"
            f"========================================\n",
            flush=True,
        )

    return JsonResponse(
        {
            "status": "ok",
            "message": "OTP code sent.",
            "email": email,
            "mode": mode,
            "expires_in_seconds": ttl_minutes * 60,
        },
        status=200,
    )


@csrf_exempt
@require_POST
def verify_otp_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/auth/verify-otp/
    بررسی کد ۶ رقمی برای ورود (Login) یا ثبت‌نام (Register) همراه با محافظت در برابر Brute-Force.
    """
    data = _parse_json_body(request)
    email = str(data.get("email", "")).strip().lower()
    otp_code = str(data.get("otp_code", "")).strip()

    if not email or len(otp_code) != 6 or not otp_code.isdigit():
        return JsonResponse(
            {"error": "Invalid email or 6-digit OTP code."}, status=400
        )

    max_attempts = int(getattr(settings, "OTP_MAX_VERIFY_ATTEMPTS", 5))
    ttl_seconds = int(getattr(settings, "OTP_TTL_MINUTES", 5)) * 60

    with transaction.atomic():
        otp_record = (
            OtpVerification.objects.select_for_update()
            .filter(email=email, is_used=False)
            .order_by("-created_at")
            .first()
        )

        if not otp_record or not otp_record.is_valid():
            return JsonResponse(
                {"error": "Invalid or expired OTP code."}, status=400
            )

        attempt_key = f"otp:verify:fail:{otp_record.id}"
        if not hmac.compare_digest(str(otp_record.otp_code), otp_code):
            attempts = _increment_rate_limit(attempt_key, ttl_seconds)
            if attempts >= max_attempts:
                otp_record.is_used = True
                otp_record.save(update_fields=["is_used"])
                return JsonResponse(
                    {"error": "Too many failed attempts. Please request a new OTP code."},
                    status=429,
                )
            return JsonResponse(
                {"error": "Invalid or expired OTP code."}, status=400
            )

        chosen_username = (otp_record.username or "").strip()
        existing_player = Player.objects.select_for_update().filter(email=email).first()
        if chosen_username:
            if existing_player:
                return JsonResponse(
                    {"error": "Account already exists. Please log in."}, status=400
                )
            err = _validate_username(chosen_username)
            if err:
                return JsonResponse({"error": err}, status=400)
            player = Player.objects.create(
                email=email,
                username=chosen_username,
                mmr=1000,
                rank_tier="Simorgh Initiate",
            )
            created = True
        else:
            if not existing_player:
                return JsonResponse(
                    {"error": "Account not found. Please register first."}, status=404
                )
            player = existing_player
            created = False

        otp_record.is_used = True
        otp_record.save(update_fields=["is_used"])
        try:
            cache.delete(attempt_key)
        except Exception:
            pass

        if player.is_banned:
            return JsonResponse(
                {"error": "Your account has been suspended."}, status=403
            )

        player.last_login_at = timezone.now()
        player.save(update_fields=["last_login_at"])

        session_token = PlayerSessionToken.create_for_player(player)

    client_ip = _get_client_ip(request)
    active_match = get_active_match_for_player(player, client_ip=client_ip)

    action_str = "REGISTER+LOGIN" if created else "LOGIN"
    logger.info(
        "[AUTH SUCCESS] %s: %s (%s) | MMR: %s | ActiveMatch: %s",
        action_str,
        player.username,
        player.user_id,
        player.mmr,
        bool(active_match),
    )

    return JsonResponse(
        {
            "access_token": session_token.access_token,
            "refresh_token": session_token.refresh_token,
            "user_id": player.user_id,
            "username": player.username,
            "email": player.email,
            "mmr": player.mmr,
            "rank_tier": player.rank_tier,
            "wins": player.wins,
            "losses": player.losses,
            "abandoned_count": player.abandoned_count,
            "is_new_player": created,
            "active_match": active_match,
        },
        status=200,
    )


@require_GET
def profile_view(request: HttpRequest) -> JsonResponse:
    """
    GET /api/v1/auth/me/
    اعتبارسنجی توکن فعلی بازیکن هنگام باز کردن بازی و بازگرداندن اطلاعات پروفایل، رنک و بازی فعال (در صورت وجود)
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    client_ip = request.META.get("REMOTE_ADDR", "")
    active_match = get_active_match_for_player(player, client_ip=client_ip)
    return JsonResponse(
        {
            "user_id": player.user_id,
            "username": player.username,
            "email": player.email,
            "mmr": player.mmr,
            "rank_tier": player.rank_tier,
            "wins": player.wins,
            "losses": player.losses,
            "abandoned_count": player.abandoned_count,
            "active_match": active_match,
        },
        status=200,
    )


@require_GET
def active_match_view(request: HttpRequest) -> JsonResponse:
    """
    GET /api/v1/match/active/
    بررسی وجود بازی فعال برای بازیکن جهت نمایش دکمه Reconnect و Abandon در منوی اصلی کلاینت
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    client_ip = request.META.get("REMOTE_ADDR", "")
    active_match = get_active_match_for_player(player, client_ip=client_ip)
    return JsonResponse(
        {
            "has_active_match": active_match is not None,
            "active_match": active_match,
        },
        status=200,
    )


@csrf_exempt
@require_POST
def disconnect_match_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/match/disconnect/
    مرحله اول خروج دو مرحله‌ای (مشابه Dota 2):
    بازیکن از داخل بازی صرفاً دیسکانکت می‌کند و به منوی اصلی بازمی‌گردد بدون اینکه بازی را Abandon کند.
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    disconnected_count = disconnect_active_match_for_player(player)
    client_ip = request.META.get("REMOTE_ADDR", "")
    active_match = get_active_match_for_player(player, client_ip=client_ip)
    return JsonResponse(
        {
            "status": "ok",
            "disconnected_matches": disconnected_count,
            "active_match": active_match,
        },
        status=200,
    )


@csrf_exempt
@require_POST
def reconnect_match_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/match/reconnect/
    هنگامی که بازیکن روی دکمه Reconnect کلیک می‌کند یا ارتباط UDP او مجدداً با سرور لوپ بازی برقرار می‌شود،
    وضعیت او در دیتابیس از `disconnected` به `connected` بازمی‌گردد.
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    reconnected_count = reconnect_active_match_for_player(player)
    client_ip = request.META.get("REMOTE_ADDR", "")
    active_match = get_active_match_for_player(player, client_ip=client_ip)
    return JsonResponse(
        {
            "status": "ok",
            "reconnected_matches": reconnected_count,
            "active_match": active_match,
        },
        status=200,
    )


@csrf_exempt
@require_POST
def update_player_connection_state_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/match/player-state/
    وب‌هوک داخلی فراخوانی‌شده توسط `moba_server` هر زمان که ارتباط UDP بازیکن در لوپ بازی
    برقرار/ریکانکت (`connected`) یا قطع (`disconnected`) می‌شود.
    """
    if not _is_internal_webhook_authorized(request):
        return JsonResponse({"error": "Forbidden internal webhook."}, status=403)
    data = _parse_json_body(request)
    if not data.get("room_id") and not data.get("port"):
        return JsonResponse({"error": "room_id or port is required."}, status=400)

    result = update_player_connection_state_from_server(data)
    status_code = 200 if result.get("status") in ("ok", "ignored") else 404
    return JsonResponse(result, status=status_code)


@csrf_exempt
@require_POST
def abandon_match_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/match/abandon/
    مرحله دوم خروج دو مرحله‌ای (مشابه Dota 2 - Abandon):
    بازیکن در منوی اصلی گزینه «ترک نهایی نبرد (Abandon)» را انتخاب می‌کند.
    وضعیت او در بازی به `abandoned` تغییر کرده و دیگر امکان Reconnect به آن بازی را ندارد.
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    result = abandon_active_matches_for_player(player)
    return JsonResponse(
        {
            "status": "ok",
            "closed_matches": result.get("abandoned_matches", 0),
            **result,
        },
        status=200,
    )


@csrf_exempt
@require_POST
def report_match_result_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/match/report-result/
    وب‌هوک داخلی فراخوانی‌شده توسط `moba_server` در پایان نبرد برای ذخیره نتیجه بازی،
    آمار بازیکنان (K/D/A, Hero, Level, Gold)، بروزرسانی MMR/Rank و بستن اتاق بازی.
    """
    if not _is_internal_webhook_authorized(request):
        return JsonResponse({"error": "Forbidden internal webhook."}, status=403)
    data = _parse_json_body(request)
    if not data.get("room_id"):
        return JsonResponse({"error": "room_id is required."}, status=400)

    result = record_match_result_from_server(data)
    status_code = 200 if result.get("status") == "ok" else 404
    return JsonResponse(result, status=status_code)


@require_GET
def match_history_view(request: HttpRequest) -> JsonResponse:
    """
    GET /api/v1/match/history/
    دریافت خلاصه کارنامه بازیکن و لیست کامل تاریخچه نبردها به همراه جدول بازیکنان هر مسابقه
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    participations = list(
        MatchParticipant.objects.select_related("match_room")
        .filter(player=player)
        .exclude(match_room__status=GameMatchRoom.STATUS_WAITING)
        .order_by("-joined_at")[:60]
    )

    room_ids = [p.match_room_id for p in participations]
    all_room_participants = (
        MatchParticipant.objects.select_related("player")
        .filter(match_room_id__in=room_ids)
        .order_by("team_id", "slot_index")
    )

    participants_by_room = {}
    for rp in all_room_participants:
        participants_by_room.setdefault(rp.match_room_id, []).append(rp)

    matches_list = []
    total_kills = 0
    total_deaths = 0
    total_assists = 0

    for part in participations:
        room = part.match_room
        total_kills += part.kills
        total_deaths += part.deaths
        total_assists += part.assists

        if part.status == MatchParticipant.STATUS_ABANDONED:
            outcome = "abandoned"
        elif room.status == GameMatchRoom.STATUS_RUNNING:
            outcome = "running"
        elif room.winner_team in (1, 2):
            outcome = "win" if part.team_id == room.winner_team else "loss"
        elif room.status == GameMatchRoom.STATUS_FINISHED:
            outcome = "win" if part.is_winner else "loss"
        else:
            outcome = "canceled"

        timestamp_dt = room.finished_at or part.left_at or room.created_at
        played_at_str = timezone.localtime(timestamp_dt).strftime("%Y/%m/%d - %H:%M")

        room_players = []
        for rp in participants_by_room.get(room.id, []):
            room_players.append(
                {
                    "user_id": rp.player.user_id,
                    "username": rp.player.username,
                    "team_id": rp.team_id,
                    "slot_index": rp.slot_index,
                    "hero_id": rp.hero_id,
                    "level": rp.level,
                    "kills": rp.kills,
                    "deaths": rp.deaths,
                    "assists": rp.assists,
                    "last_hits": rp.last_hits,
                    "denies": rp.denies,
                    "gold_coins": rp.gold_coins,
                    "final_items": getattr(rp, "final_items", None) or [],
                    "status": rp.status,
                    "party_group_id": getattr(rp, "party_group_id", ""),
                    "is_me": rp.player_id == player.id,
                }
            )

        matches_list.append(
            {
                "room_id": room.room_id,
                "is_custom_lobby": getattr(room, "is_custom_lobby", False),
                "is_party_match": bool(getattr(part, "party_group_id", "")),
                "party_group_id": getattr(part, "party_group_id", ""),
                "outcome": outcome,
                "team_id": part.team_id,
                "winner_team": room.winner_team or 0,
                "hero_id": part.hero_id,
                "level": part.level,
                "kills": part.kills,
                "deaths": part.deaths,
                "assists": part.assists,
                "last_hits": part.last_hits,
                "denies": part.denies,
                "gold_coins": part.gold_coins,
                "final_items": getattr(part, "final_items", None) or [],
                "mmr_delta": part.mmr_delta,
                "duration_sec": room.duration_sec,
                "played_at": played_at_str,
                "players": room_players,
            }
        )

    avg_kda = round(
        (total_kills + total_assists) / max(1, total_deaths), 2
    )

    return JsonResponse(
        {
            "summary": {
                "username": player.username,
                "mmr": player.mmr,
                "rank_tier": player.rank_tier,
                "wins": player.wins,
                "losses": player.losses,
                "abandoned_count": player.abandoned_count,
                "total_matches": player.total_matches,
                "win_rate_percent": player.win_rate_percent,
                "total_kills": total_kills,
                "total_deaths": total_deaths,
                "total_assists": total_assists,
                "avg_kda": avg_kda,
            },
            "matches": matches_list,
        },
        status=200,
    )


# ============================================================================
# اندپوینت‌های HTTP سیستم دوست‌یابی و جستجوی بازیکنان (Friends REST API)
# ============================================================================


@require_GET
def friends_list_view(request: HttpRequest) -> JsonResponse:
    """
    GET /api/v1/friends/
    دریافت لیست دوستان (با وضعیت آنلاین زنده)، درخواست‌های ورودی و درخواست‌های خروجی
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    payload = build_friends_payload_for_player(player)
    return JsonResponse(payload, status=200)


@require_GET
def friends_search_view(request: HttpRequest) -> JsonResponse:
    """
    GET /api/v1/friends/search/?q=<username_or_user_id>
    جستجوی بازیکنان برای ارسال درخواست دوستی
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    q = str(request.GET.get("q", "")).strip()
    if len(q) < 2:
        return JsonResponse({"results": []}, status=200)

    candidates = list(
        Player.objects.filter(
            Q(username__icontains=q) | Q(user_id__icontains=q),
            is_banned=False,
        )
        .exclude(id=player.id)
        .order_by("-mmr")[:15]
    )

    candidate_ids = [c.id for c in candidates]
    existing = Friendship.objects.filter(
        (Q(requester=player) & Q(addressee_id__in=candidate_ids))
        | (Q(addressee=player) & Q(requester_id__in=candidate_ids))
    )
    rel_map = {}
    for f in existing:
        other_id = f.addressee_id if f.requester_id == player.id else f.requester_id
        if f.status == Friendship.STATUS_ACCEPTED:
            rel_map[other_id] = "friend"
        elif f.status == Friendship.STATUS_PENDING:
            rel_map[other_id] = (
                "outgoing_pending" if f.requester_id == player.id else "incoming_pending"
            )
        else:
            rel_map[other_id] = f.status

    results = []
    for c in candidates:
        pres = get_player_presence_snapshot(c.user_id)
        results.append(
            {
                "user_id": c.user_id,
                "username": c.username,
                "mmr": c.mmr,
                "rank_tier": c.rank_tier,
                "online": pres["online"],
                "relationship": rel_map.get(c.id, "none"),
            }
        )

    return JsonResponse({"results": results}, status=200)


@csrf_exempt
@require_POST
def send_friend_request_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/friends/request/
    body: {"target_user_id": "..."} یا {"username": "..."}
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    data = _parse_json_body(request)
    target_uid = str(data.get("target_user_id", "")).strip()
    target_username = str(data.get("username", "")).strip()

    target = None
    if target_uid:
        target = Player.objects.filter(user_id=target_uid, is_banned=False).first()
    elif target_username:
        target = Player.objects.filter(username__iexact=target_username, is_banned=False).first()

    if not target:
        return JsonResponse({"error": "Player not found"}, status=404)
    if target.id == player.id:
        return JsonResponse({"error": "Cannot add yourself"}, status=400)

    existing = Friendship.objects.filter(
        (Q(requester=player) & Q(addressee=target))
        | (Q(requester=target) & Q(addressee=player))
    ).first()

    if existing:
        if existing.status == Friendship.STATUS_BLOCKED:
            return JsonResponse({"error": "Unable to send friend request."}, status=403)
        if existing.status == Friendship.STATUS_ACCEPTED:
            return JsonResponse({"error": "Already friends"}, status=400)
        if existing.status == Friendship.STATUS_PENDING:
            if existing.requester_id == target.id:
                existing.status = Friendship.STATUS_ACCEPTED
                existing.save(update_fields=["status", "updated_at"])
                push_social_event_to_user_sync(
                    target.user_id,
                    {
                        "event": "notification",
                        "kind": "friend_accepted",
                        "title": "FRIEND ACCEPTED",
                        "message": f"{player.username} accepted your friend request.",
                    },
                )
                push_social_event_to_user_sync(
                    target.user_id,
                    {"event": "friends_updated", **build_friends_payload_for_player(target)},
                )
                return JsonResponse(
                    {
                        "status": "accepted",
                        "message": f"You are now friends with {target.username}.",
                        **build_friends_payload_for_player(player),
                    },
                    status=200,
                )
            return JsonResponse({"error": "Friend request already pending"}, status=400)
        existing.requester = player
        existing.addressee = target
        existing.status = Friendship.STATUS_PENDING
        existing.save(update_fields=["requester", "addressee", "status", "updated_at"])
        fr_obj = existing
    else:
        fr_obj = Friendship.objects.create(
            requester=player,
            addressee=target,
            status=Friendship.STATUS_PENDING,
        )

    push_social_event_to_user_sync(
        target.user_id,
        {
            "event": "notification",
            "kind": "friend_request",
            "title": "FRIEND REQUEST",
            "message": f"{player.username} sent you a friend request.",
            "request_id": fr_obj.id,
        },
    )
    push_social_event_to_user_sync(
        target.user_id,
        {"event": "friends_updated", **build_friends_payload_for_player(target)},
    )

    return JsonResponse(
        {
            "status": "pending",
            "message": f"Friend request sent to {target.username}.",
            **build_friends_payload_for_player(player),
        },
        status=200,
    )


@csrf_exempt
@require_POST
def respond_friend_request_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/friends/respond/
    body: {"request_id": 12, "accept": true}
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    data = _parse_json_body(request)
    try:
        req_id = int(data.get("request_id", 0))
    except Exception:
        req_id = 0
    accept = bool(data.get("accept", False))

    fr = (
        Friendship.objects.select_related("requester", "addressee")
        .filter(id=req_id, addressee=player, status=Friendship.STATUS_PENDING)
        .first()
    )
    if not fr:
        return JsonResponse({"error": "Friend request not found"}, status=404)

    fr.status = Friendship.STATUS_ACCEPTED if accept else Friendship.STATUS_DECLINED
    fr.save(update_fields=["status", "updated_at"])

    if accept:
        push_social_event_to_user_sync(
            fr.requester.user_id,
            {
                "event": "notification",
                "kind": "friend_accepted",
                "title": "NEW FRIEND",
                "message": f"{player.username} accepted your friend request.",
            },
        )
    push_social_event_to_user_sync(
        fr.requester.user_id,
        {"event": "friends_updated", **build_friends_payload_for_player(fr.requester)},
    )

    return JsonResponse(
        {
            "status": fr.status,
            "message": (
                f"You are now friends with {fr.requester.username}."
                if accept
                else f"Declined request from {fr.requester.username}."
            ),
            **build_friends_payload_for_player(player),
        },
        status=200,
    )


@csrf_exempt
@require_POST
def remove_friend_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/friends/remove/
    body: {"friend_user_id": "..."}
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    data = _parse_json_body(request)
    friend_uid = str(data.get("friend_user_id", "")).strip()
    if not friend_uid:
        return JsonResponse({"error": "friend_user_id is required"}, status=400)

    other = Player.objects.filter(user_id=friend_uid).first()
    if not other:
        return JsonResponse({"error": "Player not found"}, status=404)

    qs = Friendship.objects.filter(
        (Q(requester=player) & Q(addressee=other))
        | (Q(requester=other) & Q(addressee=player))
    )
    existing_rel = qs.first()
    action_message = "No relationship found."
    if existing_rel:
        if existing_rel.status == Friendship.STATUS_PENDING:
            if existing_rel.requester_id == player.id:
                action_message = f"Canceled friend request to {other.username}."
            else:
                action_message = f"Declined friend request from {other.username}."
        else:
            action_message = f"Removed {other.username} from friends."

    deleted_count, _ = qs.delete()

    if deleted_count > 0:
        push_social_event_to_user_sync(
            other.user_id,
            {"event": "friends_updated", **build_friends_payload_for_player(other)},
        )

    return JsonResponse(
        {
            "status": "ok",
            "removed": deleted_count > 0,
            "message": action_message,
            **build_friends_payload_for_player(player),
        },
        status=200,
    )


# ============================================================================
# اندپوینت‌های مدیریت پچ کلاینت و Game Coordinator (مشابه Dota 2)
# ============================================================================


@require_GET
def latest_patch_view(request: HttpRequest) -> JsonResponse:
    """
    GET /api/v1/client/patch/latest/?include_manifest=0
    دریافت وضعیت فعلی Game Coordinator و اطلاعات آخرین پچ فعال کلاینت
    """
    include_manifest = request.GET.get("include_manifest", "0").strip() in ("1", "true", "yes")
    payload = build_coordinator_status_payload(include_manifest=include_manifest)
    return JsonResponse(payload, status=200)


@require_GET
def patch_manifest_view(request: HttpRequest, version: str) -> JsonResponse:
    """
    GET /api/v1/client/patch/manifest/<version>/
    دریافت مانیفست کامل فایل‌ها (path, sha256, size) برای دانلود تفاضلی (Delta Update)
    """
    patch = ClientPatchRelease.objects.filter(version=version.strip()).first()
    if not patch:
        return JsonResponse({"error": f"Patch version '{version}' not found."}, status=404)
    return JsonResponse(
        serialize_patch_summary(patch, include_manifest=True),
        status=200,
    )


@csrf_exempt
@require_POST
def set_coordinator_state_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/client/coordinator/set/
    تغییر آنی وضعیت Game Coordinator (online | updating | maintenance) توسط اسکریپت دیپلوی یا ادمین
    """
    if not _is_internal_webhook_authorized(request):
        return JsonResponse({"error": "Forbidden internal endpoint."}, status=403)

    data = _parse_json_body(request)
    mode = str(data.get("mode", GameCoordinatorConfig.MODE_ONLINE)).strip().lower()
    valid_modes = {
        GameCoordinatorConfig.MODE_ONLINE,
        GameCoordinatorConfig.MODE_UPDATING,
        GameCoordinatorConfig.MODE_MAINTENANCE,
    }
    if mode not in valid_modes:
        return JsonResponse({"error": f"Invalid mode: {mode}"}, status=400)

    coord = GameCoordinatorConfig.get_solo()
    coord.mode = mode
    if "banner_message" in data:
        coord.banner_message = str(data.get("banner_message", "")).strip()[:240]
    if "block_matchmaking" in data and mode == GameCoordinatorConfig.MODE_ONLINE:
        coord.block_matchmaking = bool(data.get("block_matchmaking"))
    else:
        coord.block_matchmaking = mode != GameCoordinatorConfig.MODE_ONLINE
    coord.save()

    broadcast_coordinator_state_sync(event_name="coordinator_state")
    return JsonResponse(
        {
            "status": "ok",
            **build_coordinator_status_payload(include_manifest=False),
        },
        status=200,
    )


@csrf_exempt
@require_POST
def publish_patch_release_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/client/patch/publish/
    ثبت و فعال‌سازی یک پچ جدید در دیتابیس و ارسال اعلان آنی patch_available روی وب‌سوکت /ws/coordinator/
    """
    if not _is_internal_webhook_authorized(request):
        return JsonResponse({"error": "Forbidden internal endpoint."}, status=403)

    data = _parse_json_body(request)
    version = str(data.get("version", "")).strip()
    if not version:
        return JsonResponse({"error": "version is required."}, status=400)

    try:
        build_number = int(data.get("build_number", 0))
    except Exception:
        build_number = 0
    if build_number <= 0:
        return JsonResponse({"error": "build_number must be a positive integer."}, status=400)

    min_supported_build = int(data.get("min_supported_build", build_number) or build_number)
    title = str(data.get("title", f"Patch {version}")).strip()[:128]
    release_notes = str(data.get("release_notes", "")).strip()
    base_download_url = str(data.get("base_download_url", "")).strip()
    if not base_download_url:
        return JsonResponse({"error": "base_download_url is required."}, status=400)

    files = data.get("files", [])
    if not isinstance(files, list) or not files:
        return JsonResponse({"error": "files manifest list is required."}, status=400)

    total_size = 0
    clean_files = []
    for item in files:
        if not isinstance(item, dict):
            continue
        p_str = str(item.get("path", "")).strip().replace("\\", "/")
        sha = str(item.get("sha256", "")).strip().lower()
        sz = int(item.get("size", 0) or 0)
        if not p_str or len(sha) != 64:
            continue
        clean_files.append({"path": p_str, "sha256": sha, "size": sz})
        total_size += sz

    if not clean_files:
        return JsonResponse({"error": "No valid file entries (path + 64-char sha256) in manifest."}, status=400)

    is_mandatory = bool(data.get("is_mandatory", True))
    activate_now = bool(data.get("activate", True))
    set_online_after = bool(data.get("set_coordinator_online", True))

    with transaction.atomic():
        patch, _ = ClientPatchRelease.objects.update_or_create(
            version=version,
            defaults={
                "build_number": build_number,
                "min_supported_build": min_supported_build,
                "title": title,
                "release_notes": release_notes,
                "base_download_url": base_download_url,
                "manifest_json": clean_files,
                "total_size_bytes": total_size,
                "is_mandatory": is_mandatory,
                "is_active": activate_now,
                "published_at": timezone.now() if activate_now else None,
            },
        )
        if set_online_after:
            coord = GameCoordinatorConfig.get_solo()
            coord.mode = GameCoordinatorConfig.MODE_ONLINE
            coord.block_matchmaking = False
            coord.banner_message = ""
            coord.save()

    broadcast_coordinator_state_sync(event_name="patch_available" if activate_now else "coordinator_state")
    return JsonResponse(
        {
            "status": "ok",
            "patch": serialize_patch_summary(patch, include_manifest=False),
            **build_coordinator_status_payload(include_manifest=False),
        },
        status=200,
    )


@csrf_exempt
@require_GET
def live_matches_view(request: HttpRequest) -> JsonResponse:
    """
    GET /api/v1/match/live/
    برگرداندن لیست بازی‌های آنلاین در حال اجرا برای صفحه WATCH LIVE با امکان فیلتر و مرتب‌سازی.
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    client_ip = request.META.get("REMOTE_ADDR", "")
    matches = list_live_matches_for_watch(player, client_ip=client_ip)

    q = str(request.GET.get("q", "")).strip().lower()
    hero_id_str = str(request.GET.get("hero_id", "")).strip()
    rank_tier = str(request.GET.get("rank_tier", "")).strip().lower()
    mode = str(request.GET.get("mode", "all")).strip().lower()
    friends_only = str(request.GET.get("friends_only", "")).strip().lower() in ("1", "true", "yes")
    sort_by = str(request.GET.get("sort", "mmr")).strip().lower()

    hero_id_filter = int(hero_id_str) if hero_id_str.isdigit() and int(hero_id_str) > 0 else 0

    filtered = []
    for m in matches:
        if mode == "ranked" and m["is_custom_lobby"]:
            continue
        if mode == "custom" and not m["is_custom_lobby"]:
            continue
        if friends_only and not m["has_friend"]:
            continue
        if rank_tier and rank_tier != "all" and m["rank_tier"].lower() != rank_tier:
            continue
        if hero_id_filter > 0 and not any(p["hero_id"] == hero_id_filter for p in m["players"]):
            continue
        if q:
            in_room = q in m["room_id"].lower()
            in_players = any(q in p["username"].lower() for p in m["players"])
            if not (in_room or in_players):
                continue
        filtered.append(m)

    if sort_by == "spectators":
        filtered.sort(key=lambda x: (-x["spectator_count"], -x["avg_mmr"]))
    elif sort_by == "duration":
        filtered.sort(key=lambda x: (-x["duration_sec"], -x["avg_mmr"]))
    else:
        filtered.sort(key=lambda x: (-x["avg_mmr"], -x["spectator_count"]))

    return JsonResponse({"status": "ok", "matches": filtered}, status=200)


@csrf_exempt
@require_POST
def spectate_match_view(request: HttpRequest) -> JsonResponse:
    """
    POST /api/v1/match/spectate/
    صدور تیکت امن تماشاگر (Spectator) در Redis برای ورود مهمان به بازی آنلاین.
    """
    player = _resolve_authenticated_player(request)
    if not player:
        return JsonResponse({"error": "Invalid or expired session token."}, status=401)

    data = _parse_json_body(request)
    room_id = str(data.get("room_id", "")).strip()
    if not room_id:
        return JsonResponse({"error": "room_id is required."}, status=400)

    client_ip = request.META.get("REMOTE_ADDR", "")
    res = issue_spectator_ticket_for_room(player, room_id, client_ip=client_ip)
    status_code = int(res.pop("status_code", 200))
    if "error" in res:
        return JsonResponse(res, status=status_code)
    return JsonResponse({"status": "ok", "spectate": res}, status=200)