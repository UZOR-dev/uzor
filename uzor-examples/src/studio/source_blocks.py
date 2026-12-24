"""Read only decoder-requested source blocks without retiming or remuxing.

The archive is read-only. A changed file revision has a separate cache.
Only a complete block is published, and no existing file is removed.
"""
from contextlib import contextmanager
import hashlib
from pathlib import Path
import secrets
import shutil
import uuid

BLOCK = 512 * 1024
LIMIT = 128 * 1024 * 1024
RESERVE = 5 * 1024**3


class Span:
    status = 206

    def __init__(self, lo, hi, size):
        self.lo, self.hi = lo, hi
        self.headers = {"Content-Length": str(hi - lo),
                        "Content-Range": f"bytes {lo}-{hi-1}/{size}", "Accept-Ranges": "bytes"}

    def getheader(self, name):
        return self.headers.get(name)


class LocalBlocks:
    """A seekable source for the existing short-lived loopback adapter."""

    def __init__(self, path, root, limit=LIMIT):
        self.path = Path(path).resolve(strict=True)
        self.revision = self._stamp()
        self.size = self.revision[1]
        if not self.path.is_file() or not self.size:
            raise ValueError("expected a nonempty media file")
        key = hashlib.sha256(repr(self.revision).encode()).hexdigest()
        self.folder = Path(root) / "sources" / key
        self.folder.mkdir(parents=True, exist_ok=True)
        self.route = "/" + secrets.token_hex(18)
        self.imported = self.served = 0
        self.failure = None
        self.limit = limit
        self.stored = sum(p.stat().st_size for p in self.folder.glob("*.block"))

    def _stamp(self):
        st = self.path.stat()
        return (str(self.path), st.st_size, st.st_mtime_ns, st.st_ino)

    def _read(self, index):
        start = index * BLOCK
        length = min(BLOCK, self.size - start)
        path = self.folder / f"{index:016x}.block"
        if path.is_file():
            if path.stat().st_size != length:
                raise ValueError("incomplete source block")
            return path.read_bytes()
        if length <= 0 or self.stored + length > self.limit:
            raise ValueError("local source cache limit reached")
        if shutil.disk_usage(self.folder).free < RESERVE + length:
            raise ValueError("insufficient space for source blocks")
        with self.path.open("rb") as src:
            src.seek(start)
            data = src.read(length)
        if len(data) != length or self._stamp() != self.revision:
            raise ValueError("source changed during inspection")
        part = path.with_suffix("." + uuid.uuid4().hex + ".partial")
        with part.open("xb") as file:
            file.write(data)
        part.rename(path)
        self.imported += length
        self.stored += length
        return data

    @contextmanager
    def open(self, _, byte_range):
        a, b = byte_range[6:].split("-")
        lo, hi = int(a), min(int(b) + 1, self.size) if b else self.size
        if not 0 <= lo < hi <= self.size:
            raise ValueError("source range outside file")
        yield Span(lo, hi, self.size)

    def chunks(self, span):
        pos = span.lo
        while pos < span.hi:
            idx, offset = divmod(pos, BLOCK)
            data = self._read(idx)
            block = data[offset:offset + min(BLOCK, span.hi - pos)]
            if not block:
                raise ValueError("short local source block")
            self.served += len(block)
            pos += len(block)
            yield block

    def fingerprint(self):
        n = min(65536, self.size)
        edges = [b"".join(self.chunks(Span(i, i + n, self.size))) for i in (0, self.size-n)]
        return hashlib.sha256(b"".join(edges)).hexdigest()

    def receipt(self):
        if self.failure:
            raise ValueError(self.failure)
        if self._stamp() != self.revision:
            raise ValueError("source changed during inspection")
        return dict(blockBytes=BLOCK, limitBytes=self.limit, cachedBytes=self.stored,
                    archiveBytesRead=self.imported, servedBytes=self.served)
