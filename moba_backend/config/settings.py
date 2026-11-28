import os
from pathlib import Path

BASE_DIR = Path(__file__).resolve().parent.parent

# ریشه اصلی پروژه سیمرغ (جایی که Cargo.toml و moba_server قرار دارند)
WORKSPACE_ROOT = Path(
    os.environ.get("SIMORGH_WORKSPACE_ROOT", str(BASE_DIR.parent))
).resolve()

SECRET_KEY = os.environ.get(
    "DJANGO_SECRET_KEY",
    "simorgh-moba-custom-secret-key-2026-no-drf-no-auth-contrib",
)

DEBUG = os.environ.get("DJANGO_DEBUG", "1") in ("1", "true", "True")

ALLOWED_HOSTS = ["*"]

INSTALLED_APPS = [
    "daphne",
    "django.contrib.admin",
    "django.contrib.auth",
    "django.contrib.contenttypes",
    "django.contrib.sessions",
    "django.contrib.messages",
    "django.contrib.staticfiles",
    "channels",
    "core.apps.CoreConfig",
]

MIDDLEWARE = [
    "django.middleware.security.SecurityMiddleware",
    "django.contrib.sessions.middleware.SessionMiddleware",
    "django.middleware.common.CommonMiddleware",
    "django.middleware.csrf.CsrfViewMiddleware",
    "django.contrib.auth.middleware.AuthenticationMiddleware",
    "django.contrib.messages.middleware.MessageMiddleware",
    "django.middleware.clickjacking.XFrameOptionsMiddleware",
]

ROOT_URLCONF = "config.urls"

TEMPLATES = [
    {
        "BACKEND": "django.template.backends.django.DjangoTemplates",
        "DIRS": [],
        "APP_DIRS": True,
        "OPTIONS": {
            "context_processors": [
                "django.template.context_processors.debug",
                "django.template.context_processors.request",
                "django.contrib.auth.context_processors.auth",
                "django.contrib.messages.context_processors.messages",
            ],
        },
    },
]

ASGI_APPLICATION = "config.asgi.application"
WSGI_APPLICATION = "config.wsgi.application"

# تنظیمات دیتابیس PostgreSQL
DATABASES = {
    "default": {
        "ENGINE": "django.db.backends.postgresql",
        "NAME": os.environ.get("POSTGRES_DB", "simorgh_moba"),
        "USER": os.environ.get("POSTGRES_USER", "postgres"),
        "PASSWORD": os.environ.get("POSTGRES_PASSWORD", "postgres"),
        "HOST": os.environ.get("POSTGRES_HOST", "127.0.0.1"),
        "PORT": os.environ.get("POSTGRES_PORT", "5432"),
    }
}

# آدرس یکتای Redis (در کل بک‌اند فقط از همین یک متغیر استفاده می‌شود)
REDIS_URL = os.environ.get("REDIS_URL", "redis://127.0.0.1:6379/0")

CHANNEL_LAYERS = {
    "default": {
        "BACKEND": "channels_redis.core.RedisChannelLayer",
        "CONFIG": {
            "hosts": [
                {
                    "address": REDIS_URL,
                    "socket_timeout": None,
                    "socket_connect_timeout": 5,
                }
            ],
        },
    },
}

# تنظیمات Matchmaking و اجرای سرویس systemd سرور بازی
MATCHMAKING_PLAYERS_PER_MATCH = int(os.environ.get("MATCHMAKING_PLAYERS_PER_MATCH", "1"))
GAME_SERVER_HOST = os.environ.get("GAME_SERVER_HOST", "172.21.13.50")
GAME_SERVER_PORT_START = int(os.environ.get("GAME_SERVER_PORT_START", "4433"))
GAME_SERVER_PORT_END = int(os.environ.get("GAME_SERVER_PORT_END", "4550"))
GAME_SERVER_SERVICE_NAME = os.environ.get("GAME_SERVER_SERVICE_NAME", "moba-server")
INTERNAL_WEBHOOK_SECRET = os.environ.get("INTERNAL_WEBHOOK_SECRET", "simorgh-internal-webhook-secret-2026")

LANGUAGE_CODE = "fa-ir"
TIME_ZONE = "Asia/Tehran"
USE_I18N = True
USE_TZ = True

STATIC_URL = "static/"
STATIC_ROOT = BASE_DIR / "staticfiles"

MEDIA_URL = "/media/"
MEDIA_ROOT = BASE_DIR / "media"

DEFAULT_AUTO_FIELD = "django.db.models.BigAutoField"

# ============================================================================
# تنظیمات ایمیل و سرویس رمز یکبارمصرف (OTP)
# ============================================================================
# حالت‌های مجاز: auto | gmail_api | smtp
# در حالت auto اگر GMAIL_REFRESH_TOKEN تنظیم شده باشد، ایمیل با اکانت جیمیل شما از طریق HTTPS (پورت 443) ارسال می‌شود.
OTP_EMAIL_PROVIDER = os.environ.get("OTP_EMAIL_PROVIDER", "auto").strip().lower()

GMAIL_CLIENT_ID = os.environ.get(
    "GMAIL_CLIENT_ID",
    "200500933944-ik5igunfhcttl8vnejsoephar5rap1mt.apps.googleusercontent.com",
).strip()
GMAIL_CLIENT_SECRET = os.environ.get(
    "GMAIL_CLIENT_SECRET",
    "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",
).strip()
GMAIL_REFRESH_TOKEN = os.environ.get("GMAIL_REFRESH_TOKEN", "1//01pmv8yuRPeqECgYIARAAGAESSQF-L9Ir9IbA0vIHx-0fPRvb6Kr2B_sEC0xb1VXE0Txj0EHWxn2tSAq_rA95dPkSaQb9KBVWknOH8iM-GcFnIel9bpYhxzQs9-M").strip()

EMAIL_BACKEND = os.environ.get(
    "EMAIL_BACKEND", "django.core.mail.backends.smtp.EmailBackend"
)
EMAIL_HOST = os.environ.get("EMAIL_HOST", "smtp.gmail.com")
EMAIL_PORT = int(os.environ.get("EMAIL_PORT", "465"))
EMAIL_USE_TLS = os.environ.get("EMAIL_USE_TLS", "0") in ("1", "true", "True")
EMAIL_USE_SSL = os.environ.get("EMAIL_USE_SSL", "1") in ("1", "true", "True")
EMAIL_TIMEOUT = int(os.environ.get("EMAIL_TIMEOUT", "15"))
EMAIL_HOST_USER = os.environ.get("EMAIL_HOST_USER", "mesterbooster@gmail.com")
EMAIL_HOST_PASSWORD = os.environ.get("EMAIL_HOST_PASSWORD", "bnxxdgrpzaigpebx")
DEFAULT_FROM_EMAIL = os.environ.get(
    "DEFAULT_FROM_EMAIL", f"Simorgh <{EMAIL_HOST_USER}>"
)

OTP_TTL_MINUTES = int(os.environ.get("OTP_TTL_MINUTES", "5"))
OTP_COOLDOWN_SECS = int(os.environ.get("OTP_COOLDOWN_SECS", "15"))
OTP_BRAND_NAME = os.environ.get("OTP_BRAND_NAME", "Simorgh")
OTP_BRAND_NAME_FA = os.environ.get("OTP_BRAND_NAME_FA", "سیمرغ")
OTP_SUPPORT_EMAIL = os.environ.get("OTP_SUPPORT_EMAIL", EMAIL_HOST_USER)

# ============================================================================
# تنظیمات Celery (با استفاده از Redis پروژه)
# ============================================================================
CELERY_BROKER_URL = os.environ.get("CELERY_BROKER_URL", REDIS_URL)
CELERY_RESULT_BACKEND = os.environ.get("CELERY_RESULT_BACKEND", REDIS_URL)
CELERY_ACCEPT_CONTENT = ["json"]
CELERY_TASK_SERIALIZER = "json"
CELERY_RESULT_SERIALIZER = "json"
CELERY_TIMEZONE = TIME_ZONE
CELERY_ENABLE_UTC = USE_TZ
CELERY_TASK_TRACK_STARTED = True
CELERY_TASK_TIME_LIMIT = 60
CELERY_TASK_SOFT_TIME_LIMIT = 45
CELERY_TASK_ACKS_LATE = True
CELERY_WORKER_PREFETCH_MULTIPLIER = 1
CELERY_BROKER_CONNECTION_RETRY_ON_STARTUP = True