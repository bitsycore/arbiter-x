# Sounds

The client's one sound, built into the program (`table/src/sound.rs`): a recording by HaelDB,
from the pack ["UI Sounds"](https://opengameart.org/content/ui-sounds-0) on OpenGameArt,
under Creative Commons Zero (CC0, <http://creativecommons.org/publicdomain/zero/1.0/>): free
to use, credit not required and given here with thanks.

| File | From | Heard when |
|---|---|---|
| `asked.adp` | UI Sounds, `#2.wav` | the game calls you: your turn begins, or it waits for you to react |

The file is cut to what is heard and written small by `table/scripts/sounds.py` (one channel,
24,000 samples a second, IMA ADPCM at 4 bits a sample; the script's first lines give the
form). The pack itself is not kept here. To change the sound: unpack the pack, change its
line in the script's `SOUNDS`, then `python3 ax.py table sounds FOLDER` (needs ffmpeg).
