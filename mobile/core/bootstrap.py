"""Starts MossDL's engine on a phone, speaking the same JSON-RPC as on desktop."""
import sys

from engine.tls import ensure_ssl_env

ensure_ssl_env()

from engine.service import EngineService, serve

service = EngineService(sys.argv[1])
# Applies a yt-dlp update downloaded earlier.
service.media_components.initialize()
try:
    # Passing the service skips desktop-only startup, such as the browser extension bridge.
    serve(sys.argv[1], service=service)
finally:
    service.close()
