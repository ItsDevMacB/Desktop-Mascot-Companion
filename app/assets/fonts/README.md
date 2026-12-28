# The fonts of the menu, on Linux

- `Inter-Regular.ttf`, `Inter-SemiBold.ttf`: [Inter](https://github.com/rsms/inter) 4.1, SIL Open Font License 1.1
  (`LICENSE-Inter.txt`). Cut down to Latin, Latin-1, Latin Extended-A, punctuation, currency and arrows, without
  hints or layout tables. Its kerning is kept as a plain `kern` table for the pairs of English and Spanish.
- `Lucide-menu.ttf`: four icons of [Lucide](https://github.com/lucide-icons/lucide) 1.96.0, ISC License
  (`LICENSE-Lucide.txt`): gamepad-2, palette, settings and pipette.

To make them again, with [fonttools](https://github.com/fonttools/fonttools) 4 and the two release files
(`Inter-4.1.zip` and `lucide-font-1.96.0.zip`, from the releases on GitHub):

    python3 -m venv venv && venv/bin/pip install fonttools
    venv/bin/python make.py Inter-4.1.zip lucide-font-1.96.0.zip

`make.py` checks the two files against the checksums of the ones it was written for.
