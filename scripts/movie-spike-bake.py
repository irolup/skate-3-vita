#!/usr/bin/env python3
"""Phase 5 C11f F1 spike: bakes a disc movie (EA VP6) into the spike's SKMV file: H.264 Annex-B access units at 960 x 544,
no B-frames, one access unit delimiter per frame, 2 Mb/s main profile (the Vita's hardware decoder), video only.

  scripts/movie-spike-bake.py <movie.vp6> <out.skm> [WxH = 960x544] [refs = 3] [bitrate = 2M]

SKMV v1: "SKMV", u32 version = 1, u32 width, u32 height, u32 fps numerator, u32 fps denominator, u32 frame count, then per
frame u32 size and the access unit (all little endian). The file goes to ux0:data/SKATEVITA/spike/coach.skm.
"""
import struct, subprocess, sys, json


def main():
    src, out = sys.argv[1], sys.argv[2]
    W, H = (int(x) for x in (sys.argv[3] if len(sys.argv) > 3 else "960x544").split("x"))
    refs = sys.argv[4] if len(sys.argv) > 4 else "3"
    bitrate = sys.argv[5] if len(sys.argv) > 5 else "2M"
    limit = []
    probe = json.loads(subprocess.check_output(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=r_frame_rate", "-of", "json", src]))
    num, den = (int(x) for x in probe["streams"][0]["r_frame_rate"].split("/"))
    raw = subprocess.check_output(["ffmpeg", "-v", "error", "-i", src, *limit, "-vf", f"scale={W}:{H}", "-pix_fmt", "yuv420p",
        "-c:v", "libx264", "-profile:v", "main", "-level", "3.1", "-bf", "0", "-refs", refs, "-b:v", bitrate, "-maxrate", bitrate, "-bufsize", "4M",
        "-g", "60", "-x264-params", "aud=1:repeat-headers=1", "-an", "-f", "h264", "-"])
    # Access units start at an access unit delimiter (NAL type 9).
    starts = []
    i = 0
    while True:
        i = raw.find(b"\x00\x00\x01", i)
        if i < 0:
            break
        if raw[i + 3] & 0x1F == 9:
            starts.append(i - 1 if i > 0 and raw[i - 1] == 0 else i)
        i += 3
    units = [raw[a:b] for a, b in zip(starts, starts[1:] + [len(raw)])]
    with open(out, "wb") as f:
        f.write(b"SKMV" + struct.pack("<IIIIII", 1, W, H, num, den, len(units)))
        for u in units:
            f.write(struct.pack("<I", len(u)) + u)
    print(f"{out}: {len(units)} frames {W}x{H} {num}/{den} fps, {len(raw) / 1024:.0f} KiB, biggest {max(map(len, units)) / 1024:.0f} KiB")

main()
