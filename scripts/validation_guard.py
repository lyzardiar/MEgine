"""Shared validation locks and completed stage manifest path rules."""

from contextlib import ExitStack, contextmanager
import errno
import ntpath
import os
from pathlib import PureWindowsPath
import re
import stat


MANIFEST = re.compile(r"retention-[A-Za-z0-9_-]+\.completed\.json")
PART = re.compile(r"[A-Za-z0-9_-][A-Za-z0-9_.-]*")


class BusyGate(Exception):
    """A different process or handle already holds the requested lock."""


def safe_part(name):
    if not PART.fullmatch(name) or name.endswith("."):
        return False
    return not (ntpath.isreserved(name) if hasattr(ntpath, "isreserved") else PureWindowsPath(name).is_reserved())


def check_manifest(root, path):
    """Check the lexical path before a caller opens the manifest."""
    prefix = root.parts
    parts = path.parts
    if (not root.is_absolute() or not path.is_absolute()
            or ".." in parts or parts[:-2] != prefix
            or not safe_part(parts[-2]) or not MANIFEST.fullmatch(parts[-1])):
        raise ValueError(f"expected a completed stage manifest inside {root}: {path}")


def ensure_lock_parent(path):
    try:
        path.mkdir()
    except FileExistsError:
        pass


@contextmanager
def windows_gate(path):
    import ctypes as ct
    from ctypes import wintypes as w

    kernel = ct.WinDLL("kernel32", use_last_error=True)
    create = kernel.CreateFileW
    create.argtypes = [w.LPCWSTR, w.DWORD, w.DWORD, w.LPVOID, w.DWORD, w.DWORD, w.HANDLE]
    create.restype = w.HANDLE
    inspect = kernel.GetFileInformationByHandle
    inspect.argtypes = [w.HANDLE, w.LPVOID]
    inspect.restype = w.BOOL
    close = kernel.CloseHandle
    close.argtypes = [w.HANDLE]
    close.restype = w.BOOL

    @contextmanager
    def opened(entry, directory):
        # Avoid following reparse points. Directory handles prevent replacement while the gate runs.
        access = 0x80 if directory else 0xC0000000
        share = 3 if directory else 0
        disposition = 3 if directory else 4
        handle = create(str(entry), access, share, None, disposition, 0x02200000, None)
        if handle == w.HANDLE(-1).value:
            error = ct.get_last_error()
            if not directory and error == 32:  # ERROR_SHARING_VIOLATION
                raise BusyGate(f"lock is busy: {entry}")
            raise ct.WinError(error)
        try:
            info = (w.DWORD * 13)()
            if not inspect(handle, ct.byref(info)):
                raise ct.WinError(ct.get_last_error())
            attributes = info[0]
            # BY_HANDLE_FILE_INFORMATION stores nNumberOfLinks at index 10.
            if (attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT
                    or bool(attributes & stat.FILE_ATTRIBUTE_DIRECTORY) != directory
                    or (not directory and info[10] != 1)):
                raise ValueError(f"unexpected validation gate path: {entry}")
            yield
        finally:
            close(handle)

    with ExitStack() as locks:
        for directory in reversed(path.parent.parents):
            locks.enter_context(opened(directory, True))
        ensure_lock_parent(path.parent)
        locks.enter_context(opened(path.parent, True))
        locks.enter_context(opened(path, False))
        yield


@contextmanager
def posix_gate(path):
    import fcntl

    ensure_lock_parent(path.parent)
    if not stat.S_ISDIR(path.parent.lstat().st_mode):
        raise ValueError(f"unexpected validation gate directory: {path.parent}")
    fd = os.open(path, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
            raise ValueError(f"unexpected validation gate file: {path}")
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as error:
            if error.errno in (errno.EACCES, errno.EAGAIN, errno.EWOULDBLOCK):
                raise BusyGate(f"lock is busy: {path}") from error
            raise
        yield
    finally:
        os.close(fd)


def exclusive_gate(path):
    """Acquire the repository lock without waiting for another holder."""
    return windows_gate(path) if os.name == "nt" else posix_gate(path)
