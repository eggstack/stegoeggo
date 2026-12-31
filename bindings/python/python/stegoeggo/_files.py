"""Failure-safe file helpers for the Python binding."""

from __future__ import annotations

import os
import stat
import tempfile
from pathlib import Path
from typing import Optional

from . import _native

_TEMP_PREFIX = ".stegoeggo-"


def _atomic_write_bytes(target: Path, data: bytes) -> None:
    target_dir = target.parent
    target_dir.mkdir(parents=True, exist_ok=True)
    try:
        existing_mode = stat.S_IMODE(target.stat().st_mode)
    except OSError:
        existing_mode = None
    fd, tmp_name = tempfile.mkstemp(prefix=_TEMP_PREFIX, suffix=".tmp", dir=str(target_dir))
    tmp_path = Path(tmp_name)
    try:
        with os.fdopen(fd, "wb") as fp:
            fp.write(data)
            fp.flush()
            os.fsync(fp.fileno())
        if existing_mode is not None:
            os.chmod(tmp_path, existing_mode)
        os.replace(tmp_path, target)
    except BaseException:
        try:
            os.unlink(tmp_path)
        except OSError:
            pass
        raise


def protect_file(
    path: str,
    request: _native.ProtectionRequest,
    output_path: Optional[str] = None,
) -> None:
    """Protect an encoded image on disk.

    Writes atomically to ``output_path`` when supplied, otherwise replaces
    ``path`` in place; on any failure the destination keeps its original bytes.
    """
    src = Path(path)
    dst = Path(output_path) if output_path is not None else src
    data = src.read_bytes()
    protected = _native.protect(data, request)
    _atomic_write_bytes(dst, protected)


def verify_file(
    path: str,
    mac_key: Optional[bytes] = None,
    resource_limits: Optional[_native.ResourceLimits] = None,
) -> _native.VerificationReport:
    """Read ``path`` and report against the canonical byte verify path."""
    data = Path(path).read_bytes()
    return _native.verify(data, mac_key=mac_key, resource_limits=resource_limits)
