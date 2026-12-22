# JPEGDEC 1.8.5 reads a code and its extra bits (up to 26) after making sure of only 17. On a 32-bit chip the rest is
# missing, and blocks with strong edges come out wrong. This fetches more bits in between.
from pathlib import Path

Import("env")

path = Path(env.subst("$PROJECT_LIBDEPS_DIR/$PIOENV/JPEGDEC/src/jpeg.inl"))
start = """            if (pZig < pEnd2 && usHuff)
            {
"""
fix = """                if (ulBitOff > (REGISTER_WIDTH - 17)) // ESP-skjerm: fix_jpegdec.py
                {
                    pBuf += (ulBitOff >> 3);
                    ulBitOff &= 7;
                    ulBits = MOTOLONG(pBuf);
                }
"""
text = path.read_bytes().decode("utf-8", "surrogateescape").replace("\r\n", "\n")
if fix not in text:
    assert text.count(start) == 2, "JPEGDEC has changed: check if it still needs fix_jpegdec.py"
    path.write_bytes(text.replace(start, start + fix).encode("utf-8", "surrogateescape"))
