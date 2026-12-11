from smtplib import SMTPException
from typing import Optional

from celery import shared_task
from celery.utils.log import get_task_logger
from django.conf import settings
from django.core.mail import EmailMultiAlternatives
from django.template.loader import render_to_string
from django.utils import timezone

from .models import OtpVerification

logger = get_task_logger(__name__)


def _build_plain_text_body(
    *,
    brand_name_fa: str,
    brand_name_en: str,
    mode: str,
    otp_code: str,
    username: str,
    ttl_minutes: int,
    requested_at: str,
    client_ip: str,
    support_email: str,
) -> str:
    is_register = mode == "register"
    action_title = "تکمیل ثبت‌نام در" if is_register else "ورود به حساب کاربری"
    greeting = f"سلام {username} عزیز،" if username else "سلام بازیکن عزیز،"

    lines = [
        f"{brand_name_fa} ({brand_name_en}) - کد تایید یکبارمصرف",
        "=" * 48,
        "",
        greeting,
        f"درخواست {action_title} {brand_name_fa} ثبت شده است.",
        "برای ادامه، کد ۶ رقمی زیر را در بازی وارد کنید:",
        "",
        f"    کد تایید شما: {otp_code}",
        "",
        f"مدت اعتبار این کد: {ttl_minutes} دقیقه",
        f"زمان درخواست: {requested_at}",
    ]
    if client_ip:
        lines.append(f"آی‌پی درخواست‌کننده: {client_ip}")

    lines.extend(
        [
            "",
            "نکته امنیتی:",
            f"- این کد را در اختیار هیچ‌کس قرار ندهید؛ تیم {brand_name_fa} هرگز این کد را از شما درخواست نمی‌کند.",
            "- اگر این درخواست از طرف شما نبوده است، این ایمیل را نادیده بگیرید.",
            "",
            f"پشتیبانی: {support_email}",
        ]
    )
    return "\n".join(lines)


@shared_task(
    bind=True,
    name="core.tasks.send_otp_email_task",
    autoretry_for=(
        SMTPException,
        ConnectionError,
        TimeoutError,
        OSError,
    ),
    retry_backoff=True,
    retry_backoff_max=60,
    retry_jitter=True,
    max_retries=3,
    acks_late=True,
)
def send_otp_email_task(
    self,
    *,
    email: str,
    otp_code: str,
    mode: str = "login",
    username: str = "",
    ttl_minutes: int = 5,
    client_ip: str = "",
    otp_id: Optional[int] = None,
) -> dict:
    """
    ارسال ایمیل رمز یکبارمصرف (OTP) به صورت غیرهمزمان با Celery از طریق SMTP استاندارد.
    """
    now = timezone.now()

    # در صورت اجرای Retry با تاخیر، از ارسال کدهای منقضی‌شده یا مصرف‌شده جلوگیری می‌شود
    if otp_id is not None:
        still_active = OtpVerification.objects.filter(
            id=otp_id,
            is_used=False,
            expires_at__gt=now,
        ).exists()
        if not still_active:
            logger.info(
                "Skipping OTP email for %s (otp_id=%s): already used or expired.",
                email,
                otp_id,
            )
            return {"status": "skipped_stale", "email": email, "otp_id": otp_id}

    normalized_mode = "register" if str(mode).strip().lower() == "register" else "login"
    brand_name_en = getattr(settings, "OTP_BRAND_NAME", "Simorgh")
    brand_name_fa = getattr(settings, "OTP_BRAND_NAME_FA", "سیمرغ")
    support_email = getattr(
        settings,
        "OTP_SUPPORT_EMAIL",
        getattr(settings, "EMAIL_HOST_USER", "support@simorgh.gg"),
    )
    from_email = getattr(
        settings,
        "DEFAULT_FROM_EMAIL",
        getattr(settings, "EMAIL_HOST_USER", ""),
    )

    local_now = timezone.localtime(now)
    requested_at = local_now.strftime("%Y/%m/%d - %H:%M")
    otp_spaced = f"{otp_code[:3]} {otp_code[3:]}" if len(otp_code) == 6 else otp_code

    action_label = "تکمیل ثبت‌نام" if normalized_mode == "register" else "ورود به حساب کاربری"
    subject = f"{otp_code} کد تایید {action_label} {brand_name_fa}"

    context = {
        "brand_name_en": brand_name_en,
        "brand_name_fa": brand_name_fa,
        "mode": normalized_mode,
        "is_register": normalized_mode == "register",
        "action_label": action_label,
        "otp_code": otp_code,
        "otp_spaced": otp_spaced,
        "otp_digits": list(otp_code),
        "username": username.strip(),
        "email": email,
        "ttl_minutes": ttl_minutes,
        "requested_at": requested_at,
        "client_ip": client_ip.strip(),
        "support_email": support_email,
        "current_year": local_now.year,
    }

    html_body = render_to_string("core/emails/otp_email.html", context)
    text_body = _build_plain_text_body(
        brand_name_fa=brand_name_fa,
        brand_name_en=brand_name_en,
        mode=normalized_mode,
        otp_code=otp_code,
        username=username.strip(),
        ttl_minutes=ttl_minutes,
        requested_at=requested_at,
        client_ip=client_ip.strip(),
        support_email=support_email,
    )

    message = EmailMultiAlternatives(
        subject=subject,
        body=text_body,
        from_email=from_email,
        to=[email.strip().lower()],
        reply_to=[support_email] if support_email else None,
        headers={
            "X-Auto-Response-Suppress": "OOF, AutoReply",
            "Auto-Submitted": "auto-generated",
        },
    )
    message.attach_alternative(html_body, "text/html")
    message.send(fail_silently=False)

    logger.info(
        "OTP email sent via SMTP to %s (mode=%s, otp_id=%s).",
        email,
        normalized_mode,
        otp_id,
    )
    return {
        "status": "sent",
        "provider": "smtp",
        "email": email,
        "mode": normalized_mode,
        "otp_id": otp_id,
    }