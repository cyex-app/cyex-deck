#!/bin/sh
# Writes the samples for tests/oracle.rs: name.aac and ffmpeg's own decoding of
# it as name.f32 (two channels). Synthetic sources only. About 60 MB.
# Usage: make-samples.sh <new or empty folder>
# For the tools that ffmpeg's encoder never uses (pulses, short KBD windows,
# grouping, 5.1), fill the folder first:
#   LENS_AAC_SAMPLES=<folder> cargo test --lib write_tool -- --ignored
set -eu
out=${1:?folder}
mkdir -p "$out"

# name, source filter, rate, channels, encoder options
make() {
    name=$1 source=$2 rate=$3 channels=$4
    shift 4
    ffmpeg -v error -nostdin -y -f lavfi -i "$source" -t 6 -ar "$rate" -ac "$channels" \
        -c:a aac "$@" -f adts "$out/$name.aac"
    # ffmpeg lowers mono by 3 dB in its own upmix. pan copies it as it is.
    if [ "$channels" = 1 ]; then
        set -- -af "pan=stereo|c0=c0|c1=c0"
    else
        set --
    fi
    ffmpeg -v error -nostdin -y -i "$out/$name.aac" "$@" -c:a pcm_f32le -f f32le "$out/$name.f32"
}

off="-aac_pns 0 -aac_tns 0 -aac_is 0 -aac_ms 0"
tones="aevalsrc='0.3*sin(2*PI*440*t)+0.2*sin(2*PI*3100*t)|0.3*sin(2*PI*660*t)+0.1*sin(2*PI*9000*t)':s=48000"
sweep="aevalsrc='0.5*sin(2*PI*(40*t+1500*t*t))|0.5*sin(2*PI*(16000*t-1200*t*t))':s=48000"
# A decaying burst every 250 ms, the two sides apart: short blocks.
clicks="aevalsrc='0.8*exp(-90*mod(t,0.25))*sin(2*PI*2500*t)|0.8*exp(-120*mod(t+0.1,0.25))*sin(2*PI*4100*t)':s=48000"
noise="anoisesrc=color=pink:amplitude=0.4:seed=7:sample_rate=48000"
# Both sides alike but for the level: mid/side and intensity.
near="aevalsrc='0.3*sin(2*PI*500*t)+0.15*(random(0)-0.5)|0.2*sin(2*PI*500*t)+0.1*(random(0)-0.5)':s=48000"
silence="anullsrc=r=48000:cl=stereo"

# The options hold several words on purpose.
# shellcheck disable=SC2086
for rate in 44100 48000; do
    for bits in 64k 128k 192k 320k; do
        make "tones-$rate-$bits" "$tones" $rate 2 -b:a $bits $off
        make "sweep-$rate-$bits" "$sweep" $rate 2 -b:a $bits $off
        make "clicks-$rate-$bits" "$clicks" $rate 2 -b:a $bits $off
        make "noise-$rate-$bits" "$noise" $rate 2 -b:a $bits $off
    done
    make "tns-clicks-$rate" "$clicks" $rate 2 -b:a 128k -aac_pns 0 -aac_tns 1 -aac_is 0
    make "tns-noise-$rate" "$noise" $rate 2 -b:a 128k -aac_pns 0 -aac_tns 1 -aac_is 0
    make "ms-near-$rate" "$near" $rate 2 -b:a 128k -aac_pns 0 -aac_tns 0 -aac_is 0 -aac_ms 1
    make "is-near-$rate" "$near" $rate 2 -b:a 64k -aac_pns 0 -aac_tns 0 -aac_is 1
    make "is-clicks-$rate" "$clicks" $rate 2 -b:a 64k -aac_pns 0 -aac_tns 1 -aac_is 1
    make "pns-noise-$rate" "$noise" $rate 2 -b:a 96k -aac_pns 1
    make "pns-near-$rate" "$near" $rate 2 -b:a 64k -aac_pns 1
    make "silence-$rate" "$silence" $rate 2 -b:a 128k
    make "mono-sweep-$rate" "$sweep" $rate 1 -b:a 96k $off
    make "mono-clicks-$rate" "$clicks" $rate 1 -b:a 64k -aac_pns 0
done
for rate in 8000 11025 12000 16000 22050 24000 32000 64000 88200 96000; do
    make "rate-sweep-$rate" "$sweep" $rate 2 -b:a 64k -aac_pns 0
    make "rate-clicks-$rate" "$clicks" $rate 2 -b:a 64k -aac_pns 0
done
for file in "$out"/tools-*.aac; do
    [ -e "$file" ] || continue
    # The gains of the decoder's own downmix.
    case $file in
        *mono*) mix="pan=stereo|c0=c0|c1=c0" ;;
        *surround*)
            mix="pan=stereo|c0=0.41421356*FL+0.29289322*FC+0.29289322*BL"
            mix="$mix|c1=0.41421356*FR+0.29289322*FC+0.29289322*BR"
            ;;
        *) mix=anull ;;
    esac
    ffmpeg -v error -nostdin -y -i "$file" -af "$mix" -c:a pcm_f32le -f f32le "${file%.aac}.f32"
done
ls "$out"/*.aac | wc -l
