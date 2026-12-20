"""Offline regression checks for public windows and source-only projects."""
from fractions import Fraction
import json
from pathlib import Path
import tempfile
import unittest
import wave

import numpy as np

from broadcast import select, ReviewError
from inspect_media import brief, provider
from media_window import project


class WindowTests(unittest.TestCase):
    def test_seek_cache_copies_only_touched_blocks_and_preserves_bytes(self):
        from source_blocks import BLOCK, LocalBlocks
        import hashlib
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "original.mov"
            original = b"abc" * BLOCK
            path.write_bytes(original)
            cold = LocalBlocks(path, folder, 2 * BLOCK)
            self.assertEqual(cold.fingerprint(), hashlib.sha256(original[:65536]+original[-65536:]).hexdigest())
            self.assertEqual(cold.receipt()["archiveBytesRead"], 2 * BLOCK)
            warm = LocalBlocks(path, folder, 2 * BLOCK)
            with warm.open(None, "bytes=900-1000") as span:
                self.assertEqual(span.getheader("Content-Range"), f"bytes 900-1000/{len(original)}")
                self.assertEqual(b"".join(warm.chunks(span)), original[900:1001])
            self.assertEqual(warm.receipt()["archiveBytesRead"], 0)
            with self.assertRaisesRegex(ValueError, "cache limit"):
                with warm.open(None, f"bytes={BLOCK}-") as span:
                    list(warm.chunks(span))
            with path.open("ab") as file:
                file.write(b"x")
            with self.assertRaisesRegex(ValueError, "changed"):
                warm.receipt()
            self.assertNotEqual(warm.folder, LocalBlocks(path, folder).folder)

    def test_platform_links_have_distinct_live_and_vod_clocks(self):
        for url, name, mode, start in [
            ("https://kick.com/desk", "kick", "live", 0),
            ("https://kick.com/desk/videos/00000000-0000-0000-0000-000000000001?t=32", "kick", "vod", 32),
            ("https://www.twitch.tv/desk", "twitch", "live", 0),
            ("https://twitch.tv/videos/1234?t=1h02m03s", "twitch", "vod", 3723),
            ("https://youtu.be/01234567890?start=8", "youtube", None, 8),
        ]:
            with self.subTest(url=url):
                info, hint = provider(url)
                self.assertEqual((info["provider"], info.get("mode"), hint), (name, mode, start))
        for bad in ["https://kick.com/channel/subpage", "https://twitch.tv:123/videos/42"]:
            with self.assertRaises(ValueError):
                provider(bad)

    def test_live_edge_trims_and_discontinuities(self):
        data = "#EXTM3U\n#EXTINF:2,\na.ts\n#EXTINF:2,\nb.ts\n#EXTINF:2,\nc.ts\n"
        rows, trim = select(data, "live", 0, 3.25)
        self.assertEqual(([r[4] for r in rows], trim), (["b.ts", "c.ts"], .75))
        rows, trim = select(data, "vod", 1.5, 2.5)
        self.assertEqual(([r[4] for r in rows], trim), (["a.ts", "b.ts"], 1.5))
        for tag in ["#EXT-X-DISCONTINUITY", "#EXT-X-KEY:METHOD=AES-128", "#EXT-X-GAP"]:
            with self.assertRaises(ReviewError):
                select(data.replace("c.ts", tag+"\nc.ts"), "live", 0, 4)
        with self.assertRaises(ReviewError):
            select(data, "vod", 5, 2)

    def test_brief_joins_source_seconds_with_half_open_cues(self):
        word = dict(text="now", start_s=10.4, end_s=10.6, confidence=.8)
        text = dict(cues=[dict(start_s=10.0, end_s=10.5, text="then", words=[word]),
                          dict(start_s=10.5, end_s=11.0, text="next")])
        audio = dict(coverage=[[10, 11]], attacks=[
            dict(sample=501600, source_s=10.45, rms_20ms_dbfs=-5),
            dict(sample=504000, source_s=10.5, rms_20ms_dbfs=-8)])
        report = dict(status="observed", mode="music", window=dict(start_s=10, end_s=11),
                      board=dict(status="unavailable"), text=text, video={}, audio=audio,
                      project={}, music=dict(status="unavailable"), capabilities={})
        index = brief(Path(__file__).parent, report, 2)
        events = [e for e in index["events"] if "audio_onset" in e["reasons"]]
        self.assertEqual(events[0]["speech"][0]["word"]["confidence"], .8)
        self.assertEqual(events[1]["speech"], [dict(cue=1, text="next")])
        self.assertEqual(index["frames"], 0)

    def test_speech_preserves_local_samples_and_source_time_without_stems(self):
        def read(path):
            with wave.open(str(path), "rb") as w:
                self.assertEqual((w.getframerate(), w.getnchannels()), (48000, 2))
                return w.readframes(w.getnframes())
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            pcm = np.arange(96000, dtype="<i2").reshape(-1, 2)
            cue = {"start_s": 10.25, "end_s": 10.75, "text": "test"}
            report = {"audio": {"status": "available"}, "mode": "speech",
                      "video": {}, "text": {"cues": [cue]}}
            result = project(root, (480000, pcm), report, [], [], Fraction(10), None)
            self.assertEqual(result["channels"], ["source"])
            self.assertIsNone(result["sequence"])
            self.assertEqual({p.name for p in (root/"Project").iterdir()}, {"score.json", "source.wav"})
            index = json.loads((root/"Samples/index.json").read_bytes())
            self.assertEqual(index["items"][1]["source_samples"], [492000, 516000])
            self.assertEqual(b"".join(read(root/"Samples"/r["file"]) for r in index["items"]), pcm.tobytes())


if __name__ == "__main__":
    unittest.main()
