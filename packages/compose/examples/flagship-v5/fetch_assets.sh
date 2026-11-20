#!/usr/bin/env bash
# Fetch the v5 film's third-party assets into ./assets (git-ignored). All are CC0 or OFL.
#   fonts: Inter, JetBrains Mono (SIL OFL 1.1, from github.com/google/fonts)
#   HDRIs: Poly Haven studio_small_09, brown_photostudio_02 (CC0, polyhaven.com)
set -euo pipefail
cd "$(dirname "$0")/assets"
get() { [ -s "$2" ] || curl -fsSL --retry 3 -o "$2" "$1"; echo "$2 $(wc -c < "$2")"; }
get 'https://github.com/google/fonts/raw/main/ofl/inter/Inter%5Bopsz,wght%5D.ttf' fonts/Inter.ttf
get 'https://github.com/google/fonts/raw/main/ofl/inter/OFL.txt' fonts/OFL-Inter.txt
get 'https://github.com/google/fonts/raw/main/ofl/jetbrainsmono/JetBrainsMono%5Bwght%5D.ttf' fonts/JetBrainsMono.ttf
get 'https://github.com/google/fonts/raw/main/ofl/jetbrainsmono/OFL.txt' fonts/OFL-JetBrainsMono.txt
get 'https://dl.polyhaven.org/file/ph-assets/HDRIs/hdr/2k/studio_small_09_2k.hdr' hdri/studio_small_09_2k.hdr
get 'https://dl.polyhaven.org/file/ph-assets/HDRIs/hdr/2k/brown_photostudio_02_2k.hdr' hdri/brown_photostudio_02_2k.hdr
