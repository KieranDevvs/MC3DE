using MC3DE.Formats.Archives;
using MC3DE.Formats.Audio;

namespace MC3DE.Formats.Tests;

public class AudioTests
{
    [Fact]
    public void Adpcm_frame_decodes_28_samples_with_shift_and_sign()
    {
        // filter 0, shift 0: nibble 0x1 -> 0x1000 (4096), nibble 0xF -> -4096
        var frame = new byte[16];
        frame[2] = 0xF1;
        var pcm = PsAdpcm.Decode(frame);
        Assert.Equal(28, pcm.Length);
        Assert.Equal(4096, pcm[0]);
        Assert.Equal(-4096, pcm[1]);
        Assert.Equal(0, pcm[2]);
    }

    [Fact]
    public void Wav_header_is_valid()
    {
        using var ms = new MemoryStream();
        WavWriter.Write(ms, new short[10], 18000, 2);
        var b = ms.ToArray();
        Assert.Equal("RIFF"u8.ToArray(), b[..4]);
        Assert.Equal(44 + 20, b.Length);
        Assert.Equal(18000, BitConverter.ToInt32(b, 24));
        Assert.Equal(2, BitConverter.ToInt16(b, 22));
    }

    [Fact]
    public void Sound_table_maps_sound_to_its_tone_grains()
    {
        // Minimal SBlk v3 bank: one sound (volume 120) with two tone grains panned 5 and 355 degrees.
        const int sblk = 0x18, data = 0xB0;
        var b = new byte[data + 32];
        void U16(int o, int v) => BitConverter.TryWriteBytes(b.AsSpan(o), (ushort)v);
        void U32(int o, int v) => BitConverter.TryWriteBytes(b.AsSpan(o), v);
        U32(0, 3); U32(4, 2); U32(8, sblk); U32(16, data); U32(20, 32);
        "SBlk"u8.CopyTo(b.AsSpan(sblk)); U32(sblk + 4, 3);
        U16(sblk + 0x16, 1); U16(sblk + 0x18, 2); U32(sblk + 0x1C, 0x40); U32(sblk + 0x20, 0x50); U32(sblk + 0x34, 0x60);
        b[sblk + 0x40] = 120; b[sblk + 0x41] = 13; b[sblk + 0x44] = 2; U32(sblk + 0x48, 0); // sound: volume, group, grains, first grain
        U16(sblk + 0x50, 0x00); U16(sblk + 0x52, 0x0100);                        // grain 0 -> tone 0
        U16(sblk + 0x58, 0x18); U16(sblk + 0x5A, 0x0100);                        // grain 1 -> tone 1
        for (int t = 0; t < 2; t++)
        {
            int r = sblk + 0x60 + t * 0x18;
            b[r] = (byte)(40 + t); b[r + 1] = 110; b[r + 2] = 0xC4; U16(r + 4, t == 0 ? 5 : 355); U16(r + 0x0E, t); U32(r + 0x10, t * 16);
        }
        b[data + 1] = 1; b[data + 17] = 1;                                       // end flags
        var bank = new SoundBank(b);
        var sound = Assert.Single(bank.Sounds);
        Assert.Equal(120, sound.Volume);
        Assert.Equal(13, sound.Group);
        Assert.Equal([new BankTone(0, 110, 5, Priority: 40), new BankTone(1, 110, 355, Flags: 1, Priority: 41)], sound.Tones);
        Assert.Equal([new BankGrain(1, 0x00, 0, Tone: 0), new BankGrain(1, 0x18, 0, Tone: 1)], sound.Grains!);
    }

    [Fact]
    public void Tone_center_note_maps_to_rate()
    {
        Assert.Equal(48000, SoundBank.RateFromTone(-60, 0));   // center 0xC4 = 48 kHz
        Assert.Equal(24000, SoundBank.RateFromTone(-72, 0));   // one octave down
    }

    [Fact]
    public void Stream_hash_matches_the_game()
    {
        // FUN_004F9298: rotl(h, 1) + upper(c) * i, with '\' -> '/'; case and separators do not matter.
        Assert.Equal(StreamNames.Hash(@"music\Techno\PlumpDJs_TheRubOff.rsm"), StreamNames.Hash("MUSIC/techno/plumpdjs_therubOFF.RSM"));
        Assert.Equal(0x01c83791u, StreamNames.Hash(@"music\Techno\PlumpDJs_TheRubOff.rsm"));
    }

    [GameFact]
    public void Playlists_name_most_streams()
    {
        using var assets = GameArchive.Open(GameData.PathOf("ASSETS.DAT"));
        using var streams = HashArchive.Open(GameData.PathOf("STREAMS.DAT"));
        var names = StreamNames.FromPlaylists(assets);
        int named = streams.NameHashes.Count(names.ContainsKey);
        Assert.True(named >= 1771, $"only {named} of {streams.NameHashes.Count} streams named");
    }

    [GameFact]
    public void Banks_read_tones_with_sample_rates()
    {
        using var banks = GameArchive.Open(GameData.PathOf("BANKS.DAT"));
        int sounds = 0, fromTones = 0, bankCount = 0;
        foreach (var e in banks.Entries.Where(e => e.Name.EndsWith(".bnk")).DistinctBy(e => e.Name))
        {
            var bank = new SoundBank(banks.Read(e));
            bankCount++;
            if (bank.FromToneTable) fromTones++;
            foreach (var s in bank.Samples)
            {
                sounds++;
                if (bank.FromToneTable) Assert.InRange(s.SampleRate, 1000, 192000); // SPU2 pitch range (max ~4x 48 kHz)
            }
        }
        Assert.Equal(bankCount, fromTones);
        Assert.Equal(3361, sounds);
    }

    [GameFact]
    public void Every_stream_is_rstm_and_stereo_channels_correlate()
    {
        using var streams = GameArchive.Open(GameData.PathOf("STREAMS.DAT"));
        int stereoChecked = 0;
        foreach (var e in streams.Entries)
        {
            var data = streams.Read(e);
            var rstm = Rstm.TryRead(data);
            Assert.NotNull(rstm);
            if (rstm.Channels == 2 && stereoChecked < 5)
            {
                var pcm = rstm.Decode(data);
                double sl = 0, sr = 0, slr = 0;
                for (int i = 0; i + 1 < pcm.Length; i += 2) { sl += pcm[i] * (double)pcm[i]; sr += pcm[i + 1] * (double)pcm[i + 1]; slr += pcm[i] * (double)pcm[i + 1]; }
                Assert.True(slr / Math.Sqrt(sl * sr + 1) > 0.5, $"{e.Name}: left/right not correlated");
                stereoChecked++;
            }
        }
        Assert.Equal(5, stereoChecked);
    }
}
