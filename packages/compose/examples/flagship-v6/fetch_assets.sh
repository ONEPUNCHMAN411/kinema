#!/usr/bin/env bash
# Fetch the v6 film's third-party assets into ./assets (git-ignored). All are CC0 or OFL.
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
# Space (NASA, public domain): the Deep Star Maps 2020 (svs.gsfc.nasa.gov/4851), galactic orientation,
# and the CGI Moon Kit colour map from LRO (svs.gsfc.nasa.gov/4720), converted to JPG for the browser.
mkdir -p space
get 'https://svs.gsfc.nasa.gov/vis/a000000/a004800/a004851/starmap_2020_4k_gal.exr' space/starmap_2020_4k_gal.exr
get 'https://svs.gsfc.nasa.gov/vis/a000000/a004700/a004720/lroc_color_poles_4k.tif' space/lroc_color_poles_4k.tif
[ -s space/moon_color_4k.jpg ] || python -I -c "from PIL import Image; Image.open('space/lroc_color_poles_4k.tif').convert('RGB').save('space/moon_color_4k.jpg', quality=92)"
echo "space/moon_color_4k.jpg $(wc -c < space/moon_color_4k.jpg)"
# The 3D type: Inter instanced at weight 650 (opsz 32) as a three.js typeface with GPOS kerning,
# written by the compose tool (overlaps removed with skia-pathops). Extruded by `extrudedText`.
mkdir -p type
[ -s type/inter-650.json ] || python -I ../../../tools/typeface.py fonts/Inter.ttf type/inter-650.json --wght 650 --opsz 32 >/dev/null
echo "type/inter-650.json $(wc -c < type/inter-650.json)"
