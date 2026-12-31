#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

#include "mako_ymfm.h"

void sys_warning(const char* fmt, ...) {
    va_list args;
    va_start(args, fmt);
    std::vfprintf(stderr, fmt, args);
    std::fputc('\n', stderr);
    va_end(args);
}

namespace {

constexpr uint32_t SAMPLE_RATE = 44100;
constexpr uint32_t MAX_SECONDS = 180;
constexpr uint32_t CHUNK_FRAMES = 4096;

uint16_t read_le16(const uint8_t* p) {
    return static_cast<uint16_t>(p[0] | (p[1] << 8));
}

bool read_file(const char* path, std::vector<uint8_t>& out) {
    FILE* f = std::fopen(path, "rb");
    if (!f)
        return false;
    std::fseek(f, 0, SEEK_END);
    long sz = std::ftell(f);
    if (sz <= 0) {
        std::fclose(f);
        return false;
    }
    std::fseek(f, 0, SEEK_SET);
    out.resize(static_cast<size_t>(sz));
    size_t got = std::fread(out.data(), 1, static_cast<size_t>(sz), f);
    std::fclose(f);
    return got == static_cast<size_t>(sz);
}

bool write_wav(const std::string& path, const std::vector<int16_t>& pcm) {
    FILE* f = std::fopen(path.c_str(), "wb");
    if (!f)
        return false;
    uint32_t data_bytes = static_cast<uint32_t>(pcm.size() * sizeof(int16_t));
    uint32_t riff_size = 36 + data_bytes;
    uint16_t audio_fmt = 1;
    uint16_t channels = 2;
    uint32_t sample_rate = SAMPLE_RATE;
    uint32_t byte_rate = SAMPLE_RATE * channels * 2;
    uint16_t block_align = channels * 2;
    uint16_t bits_per_sample = 16;

    std::fwrite("RIFF", 1, 4, f);
    std::fwrite(&riff_size, 4, 1, f);
    std::fwrite("WAVEfmt ", 1, 8, f);
    uint32_t fmt_size = 16;
    std::fwrite(&fmt_size, 4, 1, f);
    std::fwrite(&audio_fmt, 2, 1, f);
    std::fwrite(&channels, 2, 1, f);
    std::fwrite(&sample_rate, 4, 1, f);
    std::fwrite(&byte_rate, 4, 1, f);
    std::fwrite(&block_align, 2, 1, f);
    std::fwrite(&bits_per_sample, 2, 1, f);
    std::fwrite("data", 1, 4, f);
    std::fwrite(&data_bytes, 4, 1, f);
    std::fwrite(pcm.data(), 1, data_bytes, f);
    std::fclose(f);
    return true;
}

} // namespace

int main(int argc, char** argv) {
    if (argc < 3) {
        std::fprintf(stderr, "Usage: %s <AMUS.DAT> <output_dir> [track_base=2]\n", argv[0]);
        return 1;
    }
    const char* amus_path = argv[1];
    std::string out_dir = argv[2];
    int track_base = (argc >= 4) ? std::atoi(argv[3]) : 2;

    std::vector<uint8_t> amus;
    if (!read_file(amus_path, amus) || amus.size() < 512) {
        std::fprintf(stderr, "Failed to read %s\n", amus_path);
        return 1;
    }

    std::vector<uint16_t> ptrs;
    for (size_t i = 0; i + 1 < 512; i += 2) {
        uint16_t v = read_le16(&amus[i]);
        if (v == 0)
            break;
        ptrs.push_back(v);
    }
    if (ptrs.size() < 3) {
        std::fprintf(stderr, "Invalid DRI header in %s\n", amus_path);
        return 1;
    }

    // Entry 0 is disk link map: pairs of (disk_index, link_index)
    size_t map_off = static_cast<size_t>(ptrs[0] - 1) * 256;
    size_t map_end = static_cast<size_t>(ptrs[1] - 1) * 256;
    if (map_end > amus.size())
        map_end = amus.size();

    int rendered = 0;
    for (size_t pos = map_off; pos + 1 < map_end; pos += 2) {
        uint8_t disk = amus[pos];
        uint8_t idx = amus[pos + 1];
        if (disk == 0x1A)
            break;
        if (disk != 1 || idx == 0 || static_cast<size_t>(idx) + 1 >= ptrs.size())
            continue;
        size_t song_num = (pos - map_off) / 2 + 1;
        size_t off = static_cast<size_t>(ptrs[idx] - 1) * 256;
        size_t end = static_cast<size_t>(ptrs[idx + 1] - 1) * 256;
        if (off >= end || end > amus.size())
            continue;

        std::vector<uint8_t> song(amus.begin() + off, amus.begin() + end);
        MakoYmfm synth(static_cast<int>(SAMPLE_RATE), std::move(song));

        std::vector<int16_t> pcm;
        pcm.reserve(SAMPLE_RATE * 60 * 2);
        std::vector<int16_t> chunk(CHUNK_FRAMES * 2);

        const uint32_t max_frames = SAMPLE_RATE * MAX_SECONDS;
        const uint32_t min_frames = SAMPLE_RATE * 5;
        uint32_t total_frames = 0;
        int16_t peak = 0;
        int looped = 0;

        while (total_frames < max_frames) {
            uint32_t take = std::min(CHUNK_FRAMES, max_frames - total_frames);
            synth.Process(chunk.data(), static_cast<int>(take));
            for (uint32_t i = 0; i < take * 2; ++i) {
                int16_t s = chunk[i];
                int16_t a = (s == -32768) ? 32767 : static_cast<int16_t>(std::abs(s));
                if (a > peak)
                    peak = a;
            }
            pcm.insert(pcm.end(), chunk.begin(), chunk.begin() + take * 2);
            total_frames += take;
            int mark = 0;
            synth.get_mark(&mark, &looped);
            if (looped && total_frames >= min_frames) {
                break;
            }
        }

        // Apply short smooth fade-out if hit max duration cap (no full loop)
        if (!looped && total_frames > SAMPLE_RATE * 2) {
            uint32_t fade_frames = SAMPLE_RATE * 2;
            uint32_t start = total_frames - fade_frames;
            for (uint32_t i = 0; i < fade_frames; ++i) {
                double g = 1.0 - static_cast<double>(i) / static_cast<double>(fade_frames);
                size_t bi = static_cast<size_t>(start + i) * 2;
                pcm[bi] = static_cast<int16_t>(pcm[bi] * g);
                pcm[bi + 1] = static_cast<int16_t>(pcm[bi + 1] * g);
            }
        } else if (total_frames > 2048) {
            // 10ms anti-click taper
            uint32_t fade_frames = 441;
            uint32_t start = total_frames - fade_frames;
            for (uint32_t i = 0; i < fade_frames; ++i) {
                double g = 1.0 - static_cast<double>(i) / static_cast<double>(fade_frames);
                size_t bi = static_cast<size_t>(start + i) * 2;
                pcm[bi] = static_cast<int16_t>(pcm[bi] * g);
                pcm[bi + 1] = static_cast<int16_t>(pcm[bi + 1] * g);
            }
        }

        int track_num = track_base + static_cast<int>(song_num) - 1;
        char fname[64];
        std::snprintf(fname, sizeof(fname), "%02d_bgm%02zu.wav", track_num, song_num);
        std::string full = out_dir + "/" + fname;
        if (!write_wav(full, pcm)) {
            std::fprintf(stderr, "Failed to write %s\n", full.c_str());
            return 1;
        }
        std::printf(
            "Song %zu -> %s (%.1fs, looped=%d, peak=%d/32767)\n",
            song_num, fname, static_cast<double>(total_frames) / SAMPLE_RATE, looped, peak
        );
        ++rendered;
    }

    std::printf("Rendered %d FM tracks from %s\n", rendered, amus_path);
    return 0;
}
