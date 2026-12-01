using System.Buffers.Binary;

namespace MC3DE.Formats.Audio;

/// <summary>One sound in a bank: a PS-ADPCM range in the bank's data region.</summary>
/// <param name="SampleRate">Playback rate in Hz (from the tone's center note/fine tune; 0 if unknown).</param>
/// <param name="Looping">True if the sample has loop flags (engines, ambience).</param>
public sealed record BankSample(int Index, int Offset, int Length, bool Looping, int SampleRate = 0);

/// <summary>One tone grain of a sound: a sample played at the tone's volume (0-127) and pan (degrees, 0 = centre).</summary>
public sealed record BankTone(int Sample, int Volume, int Pan);

/// <summary>
/// A SCREAM sound (what a .td name indexes): its volume (0-127) and the tone grains it starts together.
/// Non-tone grains (types other than 0x0100) are not decoded yet and are skipped; in the engine banks they
/// occur only in unused TEST/TEMP sounds.
/// </summary>
public sealed record BankSound(int Volume, IReadOnlyList<BankTone> Tones);

/// <summary>
/// A sound-effect bank (.bnk in BANKS.DAT): Sony 989 Sound / SCREAM "SBlk" bank, version 3.
/// <code>
/// 0x00 u32 3, u32 2, u32 sblkOffset (0x18), u32 ?, u32 dataOffset, u32 dataSize
/// SBlk +0x04 u32 version (3)
///      +0x16 u16 sounds, +0x18 u16 grains, +0x1A u16 waveforms
///      +0x20 u32 grain table offset (relative to SBlk), 8 bytes per grain: u16 info, u16 type (0x0100 = tone)
///      +0x34 u32 tone table offset; a tone grain's info is the offset of its tone record in that table
/// tone  +0x02 s8 center note, +0x03 u8 center fine (1/128 semitone), +0x10 u32 data offset, +0x14 u32 size
/// rate = 48000 * 2^((60 + center + fine/128) / 12)    (center 0xC4 = -60 -> 48 kHz)
/// </code>
/// Format understanding from vgmstream's bnk_sony.c notes; implementation is independent. Falls back to
/// splitting the data at PS-ADPCM end flags when the tone table can't be read.
/// </summary>
public sealed class SoundBank
{
    private readonly byte[] _data;
    public int DataOffset { get; }
    public int DataSize { get; }
    public IReadOnlyList<BankSample> Samples { get; }

    /// <summary>True when samples (and rates) came from the tone table rather than end-flag splitting.</summary>
    public bool FromToneTable { get; }

    /// <summary>Sounds in table order (the indices .td files use). Empty when the tone table can't be read.</summary>
    public IReadOnlyList<BankSound> Sounds { get; private set; } = [];

    private readonly Dictionary<int, int> _sampleByOffset = new();

    public SoundBank(byte[] data)
    {
        if (data.Length < 0x18 || BinaryPrimitives.ReadUInt32LittleEndian(data) != 3)
            throw new InvalidDataException("Not a sound bank.");
        _data = data;
        DataOffset = BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(16));
        DataSize = Math.Min(BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(20)), data.Length - DataOffset);
        if (DataOffset <= 0 || DataSize < 0) throw new InvalidDataException("Bad bank data region.");

        var tones = ReadTones();
        FromToneTable = tones.Count > 0;
        Samples = FromToneTable ? tones : SplitAtEndFlags();
        if (FromToneTable) Sounds = ReadSounds();
    }

    /// <summary>
    /// Sound table (SBlk +0x16 count, +0x1C offset), 12 bytes per sound:
    /// +0x00 u8 volume, +0x04 u8 grain count, +0x08 u32 byte offset of the first grain in the grain table.
    /// Tone records: +0x01 u8 volume, +0x04 s16 pan in degrees.
    /// </summary>
    private List<BankSound> ReadSounds()
    {
        var result = new List<BankSound>();
        int sblk = BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(8));
        int count = BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(sblk + 0x16));
        int soundTable = sblk + BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(sblk + 0x1C));
        int grainTable = sblk + BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(sblk + 0x20));
        int toneTable = sblk + BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(sblk + 0x34));
        for (int i = 0; i < count; i++)
        {
            int r = soundTable + i * 12;
            if (r + 12 > _data.Length) break;
            int grains = _data[r + 4];
            int first = grainTable + BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(r + 8));
            var tones = new List<BankTone>();
            for (int g = 0; g < grains; g++)
            {
                int gr = first + g * 8;
                if (gr + 8 > _data.Length) break;
                if (BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(gr + 2)) != 0x0100) continue;
                int tone = toneTable + BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(gr));
                if (tone + 0x18 > _data.Length) continue;
                int offset = BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(tone + 0x10));
                if (!_sampleByOffset.TryGetValue(offset, out int sample)) continue;
                tones.Add(new BankTone(sample, _data[tone + 1], BinaryPrimitives.ReadInt16LittleEndian(_data.AsSpan(tone + 4))));
            }
            result.Add(new BankSound(_data[r], tones));
        }
        return result;
    }

    public short[] Decode(BankSample s) => PsAdpcm.Decode(_data.AsSpan(DataOffset + s.Offset, s.Length), stopAtEnd: true);

    /// <summary>SPU2 maximum pitch (0x3FFF) as a rate: the hardware clamps anything higher.</summary>
    public const int MaxSpuRate = (int)(48000L * 0x3FFF / 0x1000);

    /// <summary>Converts a tone's center note/fine to a sample rate in Hz, clamped to the SPU2 pitch range.</summary>
    public static int RateFromTone(sbyte centerNote, byte centerFine) =>
        (int)Math.Min(MaxSpuRate, Math.Round(48000.0 * Math.Pow(2, (60 + centerNote + centerFine / 128.0) / 12.0)));

    private List<BankSample> ReadTones()
    {
        var result = new List<BankSample>();
        int sblk = BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(8));
        if (sblk + 0x38 > _data.Length || !_data.AsSpan(sblk, 4).SequenceEqual("SBlk"u8)) return result;
        if (BinaryPrimitives.ReadUInt32LittleEndian(_data.AsSpan(sblk + 4)) != 3) return result;

        int grains = BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(sblk + 0x18));
        int grainTable = sblk + BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(sblk + 0x20));
        int toneTable = sblk + BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(sblk + 0x34));
        var seen = new HashSet<int>();
        for (int i = 0; i < grains; i++)
        {
            int g = grainTable + i * 8;
            if (g + 4 > _data.Length) break;
            ushort info = BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(g));
            ushort type = BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(g + 2));
            if (type != 0x0100) continue; // not a tone (silence, random, control...)
            int tone = toneTable + info;
            if (tone + 0x18 > _data.Length) continue;
            sbyte center = (sbyte)_data[tone + 2];
            byte fine = _data[tone + 3];
            int offset = BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(tone + 0x10));
            int size = BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(tone + 0x14));
            if (offset < 0 || offset >= DataSize || !seen.Add(offset)) continue;
            _sampleByOffset[offset] = result.Count;
            if (size <= 0 || offset + size > DataSize)
            {
                // Version 3 leaves the size at 0: the waveform runs to the first frame with the end flag.
                size = DataSize - offset;
                for (int f = offset; f + 16 <= DataSize; f += 16)
                    if ((_data[DataOffset + f + 1] & 1) != 0) { size = f + 16 - offset; break; }
            }
            bool looping = false;
            for (int f = offset; f + 16 <= offset + size; f += 16)
                if ((_data[DataOffset + f + 1] & 2) != 0) { looping = true; break; }
            result.Add(new BankSample(result.Count, offset, size, looping, RateFromTone(center, fine)));
        }
        return result;
    }

    private List<BankSample> SplitAtEndFlags()
    {
        var samples = new List<BankSample>();
        int start = 0;
        bool looping = false;
        for (int f = 0; f + 16 <= DataSize; f += 16)
        {
            byte flags = _data[DataOffset + f + 1];
            if ((flags & 2) != 0) looping = true;
            if ((flags & 1) != 0)
            {
                samples.Add(new BankSample(samples.Count, start, f + 16 - start, looping));
                start = f + 16;
                looping = false;
            }
        }
        if (start < DataSize) samples.Add(new BankSample(samples.Count, start, DataSize - start, looping));
        return samples;
    }
}
