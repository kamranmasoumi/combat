import json
import urllib.parse
import urllib.request
import webbrowser
from http.server import BaseHTTPRequestHandler, HTTPServer

CLIENT_ID = "200500933944-ik5igunfhcttl8vnejsoephar5rap1mt.apps.googleusercontent.com"
CLIENT_SECRET = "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"
SCOPE = "https://www.googleapis.com/auth/gmail.send"


class _OAuthHandler(BaseHTTPRequestHandler):
    auth_code = None
    error = None

    def do_GET(self):
        parsed = urllib.parse.urlparse(self.path)
        params = urllib.parse.parse_qs(parsed.query)
        if "code" in params:
            _OAuthHandler.auth_code = params["code"][0]
            body = b"<h2>OK! You can close this tab and return to the terminal.</h2>"
            self.send_response(200)
        else:
            _OAuthHandler.error = params.get("error", ["unknown_error"])[0]
            body = f"<h2>Error: {_OAuthHandler.error}</h2>".encode("utf-8")
            self.send_response(400)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format, *args):
        return


def main():
    server = HTTPServer(("127.0.0.1", 0), _OAuthHandler)
    port = server.server_address[1]
    redirect_uri = f"http://localhost:{port}"

    auth_url = "https://accounts.google.com/o/oauth2/v2/auth?" + urllib.parse.urlencode(
        {
            "client_id": CLIENT_ID,
            "redirect_uri": redirect_uri,
            "response_type": "code",
            "scope": SCOPE,
            "access_type": "offline",
            "prompt": "consent",
        }
    )

    print("Opening browser for Google authorization...")
    print("If it does not open automatically, open this URL:\n", auth_url, "\n")
    webbrowser.open(auth_url)

    server.handle_request()
    server.server_close()

    if _OAuthHandler.error or not _OAuthHandler.auth_code:
        raise RuntimeError(f"Authorization failed: {_OAuthHandler.error}")

    data = urllib.parse.urlencode(
        {
            "code": _OAuthHandler.auth_code,
            "client_id": CLIENT_ID,
            "client_secret": CLIENT_SECRET,
            "redirect_uri": redirect_uri,
            "grant_type": "authorization_code",
        }
    ).encode("utf-8")

    req = urllib.request.Request(
        "https://oauth2.googleapis.com/token",
        data=data,
        headers={"Content-Type": "application/x-www-form-urlencoded"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=15) as resp:
        tokens = json.loads(resp.read().decode("utf-8"))

    refresh_token = tokens.get("refresh_token")
    if not refresh_token:
        print("Full response:", tokens)
        raise RuntimeError("No refresh_token returned.")

    print("\n========================================")
    print("GMAIL_REFRESH_TOKEN:")
    print(refresh_token)
    print("========================================\n")


if __name__ == "__main__":
    main()