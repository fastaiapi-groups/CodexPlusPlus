"""Shared credential, transport and durable-file helpers; Python standard library only."""
from __future__ import annotations

import contextlib
import ctypes
import hashlib
import subprocess
import getpass
import json
import os
from pathlib import Path
import ssl
import sys
import tempfile
import time
from datetime import datetime, timezone
from email.utils import parsedate_to_datetime
import urllib.error
import urllib.request
from urllib.parse import urlsplit

ORIGIN = "https://fastaiapi.cloud"
H3_ORIGIN = "https://newapi.fastaiapi.cloud"
PROVIDERS = {"main": (ORIGIN, "FASTAIAPI_API_KEY"), "grok": (ORIGIN, "FASTAIAPI_GROK_API_KEY"), "h3": (H3_ORIGIN, "FASTAIAPI_H3_API_KEY")}
HTTP_USER_AGENT = "Mozilla/5.0"


MANAGED_ORIGINS = ("https://nb.tumeiai.com", "https://tumeiapi.com", "https://newapi.fastaiapi.cloud", "https://api.tumeiai.com")
# 路线1 换掉的旧地址：旧连接、旧凭据和旧任务读到时按现在的路线1 处理。
LEGACY_ORIGINS = {"http://8.137.194.180:90": MANAGED_ORIGINS[0]}
MANAGED_BACKENDS = {"newapi": MANAGED_ORIGINS, "subapi": ("https://fastaiapi.cloud",)}
MANAGED_DESCRIPTOR = Path(os.environ.get("FASTAIAPI_CONNECTION_FILE", str(Path(__file__).resolve().parents[1] / "connection.json")))

def current_origin(origin):
    return LEGACY_ORIGINS.get(origin, origin)

def managed_connection():
    if not MANAGED_DESCRIPTOR.is_file():
        return None
    descriptor = read_json(MANAGED_DESCRIPTOR)
    if "origin" in descriptor:
        descriptor["origin"] = current_origin(descriptor["origin"])
    if descriptor.get("managed") is not True or descriptor.get("origin") not in MANAGED_BACKENDS.get(descriptor.get("platform", "newapi"), ()):
        raise MediaError("Codex++ 媒体路线无效，请在应用内一键修复。")
    expected_service = "com.fastaiapi.codexplusplus." + descriptor.get("platform", "newapi") + ".media"
    if descriptor.get("service") != expected_service:
        raise MediaError("媒体凭据与平台不匹配，请在 Codex++ 中一键修复。")
    return descriptor

def same_managed_backend(origin):
    descriptor = managed_connection()
    return bool(descriptor and current_origin(origin) in MANAGED_BACKENDS.get(descriptor.get("platform", "newapi"), ()))

def managed_environment(name):
    # 托管模式读取当前用户级环境，避免已运行应用继承的旧值在一键修复后继续遮蔽新 Key。
    if sys.platform == "darwin":
        try:
            result = subprocess.run(["/bin/launchctl", "getenv", name], capture_output=True, timeout=3)
            if result.returncode:
                raise MediaError("无法读取系统环境变量，请检查权限并在 Codex++ 中一键修复。")
            return result.stdout.decode("utf-8").strip() or None
        except subprocess.TimeoutExpired:
            raise MediaError("系统环境命令超过 3 秒未响应，请处理系统授权提示后在 Codex++ 中一键修复；配置图文指引见应用概览。") from None
        except FileNotFoundError:
            raise MediaError("系统环境命令不存在，请检查系统组件；配置图文指引见 Codex++ 概览，可在处理后点击一键修复。") from None
        except PermissionError:
            raise MediaError("系统拒绝执行环境命令，请按 Codex++ 概览的配置图文指引检查用户权限，再一键修复。") from None
        except (OSError, UnicodeError):
            raise MediaError("无法执行或读取系统环境命令，请按 Codex++ 配置图文指引检查，再一键修复。") from None
    elif sys.platform == "win32":
        import winreg
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, "Environment") as registry:
                value, _ = winreg.QueryValueEx(registry, name)
                if isinstance(value, str) and value.strip():
                    return value.strip()
        except FileNotFoundError:
            return None
        except OSError:
            raise MediaError("无法读取 Windows 用户环境变量，请检查注册表权限并一键修复。") from None
        return None
    return os.environ.get(name)


def managed_key(descriptor, provider):
    origin = descriptor["origin"]
    # 系统写入失败或中断时，只用当前连接的系统凭据，不能沿用进程继承的旧账号。
    if descriptor.get("environment_configured") is not False:
        if current_origin((managed_environment("FASTAIAPI_BASE_URL") or origin).rstrip("/")) != origin:
            raise MediaError("系统环境变量与当前路线不匹配，请在 Codex++ 中一键修复并重启 Codex。")
        value = managed_environment(PROVIDERS[provider][1])
        if value:
            return normalize_key(value)
    service, account = descriptor.get("service", ""), descriptor.get("account", "")
    if service not in {"com.fastaiapi.codexplusplus.subapi.media", "com.fastaiapi.codexplusplus.newapi.media", "com.fastaiapi.codexplusplus.newapi.0.media", "com.fastaiapi.codexplusplus.newapi.1.media"}:
        raise MediaError("媒体凭据来源无效，请在 Codex++ 中一键修复。")
    if sys.platform == "darwin":
        try:
            result = subprocess.run(["/usr/bin/security", "find-generic-password", "-s", service, "-a", account, "-w"], capture_output=True, timeout=15)
        except subprocess.TimeoutExpired:
            raise MediaError("系统凭据读取超过 15 秒未响应，请完成钥匙串授权，再按 Codex++ 配置图文指引一键修复。") from None
        except OSError:
            raise MediaError("无法执行系统凭据读取，请按 Codex++ 配置图文指引检查钥匙串授权，再一键修复。") from None
        if result.returncode:
            raise MediaError("无法读取系统凭据库，请允许钥匙串访问或在 Codex++ 手动配置。")
        raw = result.stdout
    elif sys.platform == "win32":
        raw = windows_secret(service, account)
    else:
        raise MediaError("请先配置 FASTAIAPI_* 环境变量。")
    try:
        secret = json.loads(raw)
    except (ValueError, UnicodeError):
        raise MediaError("媒体凭据内容无效，请在 Codex++ 中一键修复。") from None
    if not isinstance(secret, dict) or current_origin(secret.get("origin")) != origin:
        raise MediaError("媒体 Key 与路线不匹配，请一键修复。")
    return normalize_key(secret.get("api_key"))

def windows_secret(service, account):
    from ctypes import wintypes
    class Credential(ctypes.Structure):
        _fields_ = [("Flags", wintypes.DWORD), ("Type", wintypes.DWORD), ("TargetName", wintypes.LPWSTR),
                    ("Comment", wintypes.LPWSTR), ("LastWritten", wintypes.FILETIME), ("CredentialBlobSize", wintypes.DWORD),
                    ("CredentialBlob", ctypes.POINTER(ctypes.c_ubyte)), ("Persist", wintypes.DWORD), ("AttributeCount", wintypes.DWORD),
                    ("Attributes", ctypes.c_void_p), ("TargetAlias", wintypes.LPWSTR), ("UserName", wintypes.LPWSTR)]
    try:
        api = ctypes.WinDLL("advapi32", use_last_error=True)
    except OSError:
        raise MediaError("Windows 凭据管理器不可用，请检查系统权限并一键修复。") from None
    pointer = ctypes.POINTER(Credential)()
    api.CredReadW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, ctypes.POINTER(ctypes.POINTER(Credential))]
    api.CredReadW.restype = wintypes.BOOL
    api.CredFree.argtypes = [ctypes.c_void_p]
    target = service + ":" + hashlib.sha256(account.encode()).hexdigest()
    if not api.CredReadW(target, 1, 0, ctypes.byref(pointer)):
        raise MediaError("无法读取当前路线的创作 Key，请检查 Windows 凭据管理器权限并一键修复。")
    if not pointer:
        raise MediaError("系统凭据结果无效，请在 Codex++ 中一键修复。")
    try:
        if not pointer.contents.CredentialBlob or not 0 < pointer.contents.CredentialBlobSize <= 5120:
            raise MediaError("媒体凭据大小无效，请在 Codex++ 中一键修复。")
        return ctypes.string_at(pointer.contents.CredentialBlob, pointer.contents.CredentialBlobSize)
    finally:
        api.CredFree(pointer)


def default_model(kind):
    descriptor = managed_connection()
    platforms = descriptor.get("model_defaults", {}) if descriptor else {}
    if not isinstance(platforms, dict):
        raise MediaError("媒体默认模型配置无效，请在 Codex++ 中重新选择。")
    defaults = platforms.get(descriptor.get("platform", "newapi"), {}) if descriptor else {}
    if not isinstance(defaults, dict):
        raise MediaError("媒体默认模型配置无效，请在 Codex++ 中重新选择。")
    value = defaults.get(kind)
    if value is not None and (not isinstance(value, str) or not value or len(value) > 200):
        raise MediaError("媒体默认模型配置无效，请在 Codex++ 中重新选择。")
    return value or ("gpt-image-2" if kind == "image" else "minimax-h3")


def provider_for(model):
    return "h3" if model.startswith("minimax-h3") else "grok" if model == "grok-imagine-video-1.5" else "main"


def provider_origin(provider="main"):
    if provider not in PROVIDERS:
        raise MediaError("Unknown provider; use main, grok or h3.")
    descriptor = managed_connection()
    return descriptor["origin"] if descriptor else PROVIDERS[provider][0]


def config_name(provider):
    provider_origin(provider)
    return "fastaiapi-media" + ("-" + provider if provider != "main" else "")


class MediaError(Exception):
    pass


NETWORK_HINT = ("无法连接 FastAiApi 接口：请检查目标站点、网络、代理及宿主实际联网权限。"
                "提交结果可能未知：先查平台任务并恢复公共任务 ID，不要重复提交。")


class HttpError(MediaError):
    def __init__(self, status, retry_after=0):
        # Response bodies may echo credentials, signed URLs or inline media: never log them.
        self.status = status
        self.retry_after = retry_after
        if status in (401, 403):
            message = (f"FastAiApi HTTP {status}：API Key 无效、已删除或没有该模型权限。"
                       "请在 Codex++ 中点击“一键修复”，或手动配置有效的 default 分组 Key。")
        elif status == 402:
            message = "FastAiApi HTTP 402：账户余额不足，请用户充值后再试。"
        else:
            message = f"FastAiApi HTTP {status}；为保护隐私未输出响应内容。"
        super().__init__(message)


def config_path(name="fastaiapi-media"):
    if sys.platform == "darwin":
        root = Path.home() / "Library" / "Application Support"
    elif sys.platform.startswith("win"):
        root = Path(os.environ.get("APPDATA", str(Path.home() / "AppData" / "Roaming")))
    else:
        root = Path(os.environ.get("XDG_CONFIG_HOME", str(Path.home() / ".config")))
    return root / name / "config.json"


def normalize_key(key):
    if not isinstance(key, str):
        raise MediaError("API key must be a string.")
    key = key.strip()
    if key.lower().startswith("bearer "):
        key = key[7:].strip()
    if not key or any(c.isspace() for c in key):
        raise MediaError("API key is empty or contains whitespace.")
    return key


PROJECT_DIR = ".fastaiapi-media"


def project_config_path(start=None, provider="main"):
    """Nearest provider-specific project config from the working directory upwards, or None."""
    here = Path(start or Path.cwd()).resolve()
    for directory in (here, *here.parents):
        candidate = directory / (PROJECT_DIR + ("-" + provider if provider != "main" else "")) / "config.json"
        if candidate.is_file():
            return candidate
    return None


def active_config(provider="main"):
    """(source, path) of the key that load_key will use, or (None, None)."""
    # Project copy first: it only exists because the global save was blocked (or refreshed with it),
    # so it is never older than the global file. Environment variable is a CI/server fallback.
    provider_origin(provider)
    descriptor = managed_connection()
    if descriptor:
        environment = descriptor.get("environment_configured") is not False and managed_environment(PROVIDERS[provider][1])
        return ("managed-environment" if environment else "managed-keychain"), None
    project = project_config_path(provider=provider)
    if project:
        return "project", project
    if config_path(config_name(provider)).is_file():
        return "global", config_path(config_name(provider))
    if os.environ.get(PROVIDERS[provider][1]):
        return "environment", None
    return None, None


def load_key(provider="main"):
    descriptor = managed_connection()
    if descriptor:
        return managed_key(descriptor, provider)
    source, path = active_config(provider)
    if source == "environment":
        return normalize_key(os.environ[PROVIDERS[provider][1]])
    if source is None:
        raise MediaError(f"尚未配置 {provider} 密钥，请从 {provider_origin(provider)}/keys 获取并使用 configure --provider {provider} 保存。")
    return normalize_key(read_json(path).get("api_key"))


def key_source(provider="main"):
    return active_config(provider)[0]


def json_bytes(value):
    return (json.dumps(value, ensure_ascii=False, separators=(",", ":")) + "\n").encode("utf-8")


def read_json(path):
    value = json.loads(Path(path).read_text(encoding="utf-8"))
    if not isinstance(value, dict):
        raise MediaError("Expected a JSON object.")
    return value


def write_private(path, data, *, replace=False):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    if not replace:
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(fd, "wb") as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
        return
    fd, temporary = tempfile.mkstemp(prefix=".media-api-", dir=path.parent)
    try:
        with os.fdopen(fd, "wb") as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, path)
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)


def read_key_file(path):
    """Read a key the agent wrote to a temporary file, then always delete that file."""
    path = Path(path)
    try:
        # utf-8-sig tolerates a BOM from Windows editors; strip() in normalize_key drops CRLF.
        return path.read_text(encoding="utf-8-sig")
    except OSError as error:
        raise MediaError(f"Cannot read key file: {error.strerror or error}.") from None
    finally:
        with contextlib.suppress(OSError):
            path.unlink()


def save_global(key, provider="main"):
    target = config_path(config_name(provider))
    target.parent.mkdir(parents=True, exist_ok=True)
    if os.name != "nt":
        target.parent.chmod(0o700)
    write_private(target, json_bytes({"api_key": key}), replace=True)
    return target


def save_project(key, directory=None, provider="main"):
    folder = Path(directory or Path.cwd()) / (PROJECT_DIR + ("-" + provider if provider != "main" else ""))
    folder.mkdir(parents=True, exist_ok=True)
    ignore = folder / ".gitignore"
    if not ignore.exists():
        ignore.write_text("# Contains a private API key; never commit.\n*\n", encoding="utf-8")
    target = folder / "config.json"
    write_private(target, json_bytes({"api_key": key}), replace=True)
    return target


def configure(import_legacy=False, key_file=None, provider="main"):
    provider_origin(provider)
    if import_legacy:
        raise MediaError("旧平台凭据不可迁移，请配置目标站点自己的密钥。")
    if key_file is not None:
        key = normalize_key(read_key_file(key_file))
    else:
        # Non-interactive hosts pipe the key on stdin; terminals still get a hidden prompt.
        raw = getpass.getpass(f"FastAiApi {provider} API key: ") if sys.stdin.isatty() else sys.stdin.readline()
        key = normalize_key(raw)
    try:
        target = save_global(key, provider=provider)
    except OSError:
        # Sandboxed agents (e.g. Codex workspace-write) may only write inside the project folder.
        try:
            target = save_project(key, provider=provider)
        except OSError:
            raise MediaError("系统配置目录和当前项目文件夹都无法写入，Key 未保存。"
                             "请使用可写目录，并遵守宿主实际权限设置。") from None
        return {"configured": True, "scope": "project", "config_path": str(target), "imported": False,
                "note": "系统配置目录无法写入，Key 已保存在当前项目文件夹，在本项目内立即可用。"
                        "换到其他项目会再次需要 Key；如需全局保存，请使用可写的系统配置目录。"}
    stale = project_config_path(provider=provider)
    if stale:
        # Keep a project copy from an earlier sandboxed save in sync so it cannot shadow the new key.
        with contextlib.suppress(OSError):
            write_private(stale, json_bytes({"api_key": key}), replace=True)
    return {"configured": True, "scope": "global", "config_path": str(target), "imported": False}


@contextlib.contextmanager
def lock_run(directory):
    path = Path(directory) / ".lock"
    fd = os.open(path, os.O_RDWR | os.O_CREAT, 0o600)
    with os.fdopen(fd, "r+b") as handle:
        try:
            if os.name == "nt":
                import msvcrt
                if os.fstat(handle.fileno()).st_size == 0:
                    handle.write(b"0")
                    handle.flush()
                handle.seek(0)
                msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as exc:
            raise MediaError("Another process is using this run; resume after it finishes.") from exc
        try:
            yield
        finally:
            if os.name == "nt":
                handle.seek(0)
                msvcrt.locking(handle.fileno(), msvcrt.LK_UNLCK, 1)
            else:
                fcntl.flock(handle.fileno(), fcntl.LOCK_UN)


def ssl_context():
    context = ssl.create_default_context()
    if context.cert_store_stats().get("x509_ca", 0) == 0:
        for path in ("/etc/ssl/cert.pem", "/private/etc/ssl/cert.pem",
                     "/opt/homebrew/etc/openssl@3/cert.pem", "/usr/local/etc/openssl@3/cert.pem"):
            if Path(path).is_file():
                context.load_verify_locations(cafile=path)
                break
    return context


def validate_url(url):
    parsed = urlsplit(url)
    if parsed.scheme not in {"http", "https"} or not parsed.hostname or parsed.username or parsed.password:
        raise MediaError("Expected an HTTP(S) URL without embedded credentials.")
    return parsed


def origin(url):
    p = validate_url(url)
    return p.scheme, p.hostname, p.port or (443 if p.scheme == "https" else 80)


class SafeRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        validate_url(newurl)
        if req.get_method() != "GET":
            raise MediaError("API submission redirected; stopped without resubmitting.")
        if urlsplit(req.full_url).scheme == "https" and urlsplit(newurl).scheme != "https":
            raise MediaError("Refusing an HTTPS downgrade redirect.")
        redirected = super().redirect_request(req, fp, code, msg, headers, newurl)
        if redirected is not None and origin(req.full_url) != origin(newurl):
            redirected.remove_header("Authorization")
        return redirected


def opener():
    return urllib.request.build_opener(SafeRedirect(), urllib.request.HTTPSHandler(context=ssl_context()))


def retry_seconds(value):
    try:
        return max(0, float(value))
    except (TypeError, ValueError):
        try:
            return max(0, (parsedate_to_datetime(value) - datetime.now(timezone.utc)).total_seconds())
        except (TypeError, ValueError, OverflowError):
            return 0


def api_request(method, route, key, body=None, headers=None, *, retry=False, timeout=60, provider="main"):
    if not route.startswith("/v1/") or "://" in route:
        raise MediaError("Invalid API route.")
    request_headers = {
        "Authorization": "Bearer " + key,
        "Accept": "application/json",
        # Cloudflare rejects Python urllib's default browser signature with Error 1010.
        "User-Agent": HTTP_USER_AGENT,
    }
    if body is not None:
        request_headers["Content-Type"] = "application/json"
    request_headers.update(headers or {})
    for attempt in range(3 if retry else 1):
        try:
            req = urllib.request.Request(provider_origin(provider) + route, data=body, headers=request_headers, method=method)
            with opener().open(req, timeout=timeout) as response:
                raw = response.read()
            value = json.loads(raw)
            if not isinstance(value, dict):
                raise MediaError("API response is not a JSON object.")
            if value.get("error") and not (method == "GET" and value.get("status") in {"failed", "canceled", "cancelled"}):
                raise MediaError("API reported an error; response omitted for privacy.")
            return value
        except urllib.error.HTTPError as exc:
            failure = HttpError(exc.code, retry_seconds(exc.headers.get("Retry-After")))
            can_retry = exc.code == 429 or 500 <= exc.code <= 599
        except (urllib.error.URLError, TimeoutError, ConnectionError) as exc:
            failure = MediaError(NETWORK_HINT)
            can_retry = True
        except (ValueError, UnicodeError) as exc:
            raise MediaError("API response is not valid JSON; preserve the run before any retry.") from exc
        if not retry or not can_retry or attempt == 2:
            raise failure
        delay = max(2 ** attempt, getattr(failure, "retry_after", 0))
        if delay > 60:
            raise MediaError(f"Server requires a {delay:g}-second retry delay; resume later.")
        time.sleep(delay)


def download_file(url, destination, key=None, *, provider="main"):
    validate_url(url)
    if key is not None and origin(url) != origin(provider_origin(provider)):
        raise MediaError("Credentials may only be sent to the FastAiApi origin.")
    path = Path(destination).expanduser().resolve()
    if path.exists():
        raise MediaError("Download destination already exists; select another path.")
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_name(path.name + ".part")
    headers = {"User-Agent": HTTP_USER_AGENT}
    if key:
        headers["Authorization"] = "Bearer " + key
    try:
        with opener().open(urllib.request.Request(url, headers=headers), timeout=300) as response:
            content_type = response.headers.get("Content-Type", "").lower()
            if "json" in content_type or "text/" in content_type:
                raise MediaError("Download returned a text/error response instead of media.")
            expected = response.headers.get("Content-Length")
            fd = os.open(part, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
            total = 0
            with os.fdopen(fd, "wb") as handle:
                while True:
                    chunk = response.read(1024 * 1024)
                    if not chunk:
                        break
                    handle.write(chunk)
                    total += len(chunk)
                handle.flush()
                os.fsync(handle.fileno())
            if total == 0 or (expected is not None and total != int(expected)):
                raise MediaError("Incomplete download; partial file retained. Retry to a new destination.")
            # Exclusive destination creation: a concurrent caller's output is never replaced.
            os.link(part, path)
            part.unlink()
    except (urllib.error.URLError, TimeoutError, ConnectionError) as exc:
        raise MediaError("Download interrupted; partial file retained. Retry to a new destination.") from exc
    return {"path": str(path), "bytes": total}


def audio_request(value, key):
    body = json_bytes(value)
    req = urllib.request.Request(provider_origin("main") + "/v1/audio/speech", data=body,
        headers={"Authorization": "Bearer " + key, "Content-Type": "application/json", "User-Agent": HTTP_USER_AGENT}, method="POST")
    try:
        with opener().open(req, timeout=300) as response:
            content_type = response.headers.get("Content-Type", "").lower()
            raw = response.read()
            if not raw or "json" in content_type or content_type.startswith("text/"):
                raise MediaError("音频接口未返回有效音频。")
            return raw
    except urllib.error.HTTPError as error:
        raise HttpError(error.code) from None
    except (urllib.error.URLError, TimeoutError, ConnectionError):
        raise MediaError(NETWORK_HINT) from None
