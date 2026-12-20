using System.Buffers.Binary;

namespace MC3DE.Formats.Audio;

/// <summary>One sound in a bank: a PS-ADPCM range in the bank's data region.</summary>
/// <param name="SampleRate">Playback rate in Hz (from the tone's center note/fine tune; 0 if unknown).</param>
/// <param name="Looping">True if the sample has loop flags (engines, ambience).</param>
public sealed record BankSample(int Index, int Offset, int Length, bool Looping, int SampleRate = 0);

/// <summary>
/// One tone grain of a sound: a sample played at the tone's volume (0-127) and pan (degrees, 0 = centre). A negative
/// volume or pan is not a value: −1..−4 read the sound's registers 0-3, −5 draws a random value (0-127 / 0-359), and
/// below −5 reads global register −v − 6 (SCREAM.IRX 0x3F74). BendDown / BendUp (tone +0x08 / +0x09) are the pitch-bend
/// ranges in semitones for a full negative / positive bend (0xE014). Adsr1 / Adsr2 (tone +0x0A / +0x0C) are the SPU2
/// voice envelope registers SCREAM writes at key-on (0xCF80). Flags (tone +0x0E, read at key-on 0xCD54 / 0xCFC8):
/// bit 0x01 routes the voice into its core's reverb (VMIXEL / VMIXER), bit 0x10 drops its dry output (VMIXL / VMIXR;
/// no shipped tone has it). Priority (tone +0x00, signed) is what a full voice range is stolen by (0x62BC → 0xC9E8).
/// </summary>
public sealed record BankTone(int Sample, int Volume, int Pan, int BendDown = 0, int BendUp = 0, int Adsr1 = 0, int Adsr2 = 0, int Flags = 0, int Priority = 0);

/// <summary>
/// One grain of a sound's program (SBlk grain table, 8 bytes: u32 = data (24 bits) | type &lt;&lt; 24, u16 delay in
/// 1/240 s ticks before the grain runs). <see cref="Tone"/> is the index in <see cref="BankSound.Tones"/> for a tone grain
/// (type 1 or 9; −1 when its waveform is not found); for a child-sound grain (type 5) <see cref="Child"/> is the sound
/// index in the same bank and <see cref="Volume"/> / <see cref="Pan"/> its play volume and pan (same encoding as a
/// tone's); for an LFO grain (type 4) Child, Volume, Pan and Extra hold the 16-byte LFO record as four little-endian
/// words. Grain semantics: docs/formats/audio.md "SCREAM grain sequencer".
/// </summary>
public sealed record BankGrain(int Type, int Data, int Delay, int Tone = -1, int Child = -1, int Volume = 0, int Pan = 0, int Extra = 0);

/// <summary>
/// A SCREAM sound (what a .td name indexes): its volume (0-127), its tone grains in program order and the whole grain
/// program the SCREAM sequencer runs. Group (sound record byte +1, signed) is its volume group and the voice range it
/// allocates from (SCREAM.IRX 0x40B8 → 0xC9E8).
/// </summary>
public sealed record BankSound(int Volume, IReadOnlyList<BankTone> Tones, IReadOnlyList<BankGrain>? Grains = null, int Group = 0);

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
    /// +0x00 u8 volume, +0x01 s8 group, +0x04 u8 grain count, +0x08 u32 byte offset of the first grain in the grain table.
    /// Tone records: +0x00 s8 priority, +0x01 u8 volume, +0x04 s16 pan in degrees.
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
            var program = new List<BankGrain>();
            for (int g = 0; g < grains; g++)
            {
                int gr = first + g * 8;
                if (gr + 8 > _data.Length) break;
                uint word = BinaryPrimitives.ReadUInt32LittleEndian(_data.AsSpan(gr));
                int type = (int)(word >> 24), info = (int)(word & 0xFFFFFF);
                int delay = BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(gr + 4));
                int rec = toneTable + info;
                if (type is 1 or 9)
                {
                    int index = -1;
                    if (rec + 0x18 <= _data.Length
                        && _sampleByOffset.TryGetValue(BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(rec + 0x10)), out int sample))
                    {
                        index = tones.Count;
                        tones.Add(new BankTone(sample, (sbyte)_data[rec + 1], BinaryPrimitives.ReadInt16LittleEndian(_data.AsSpan(rec + 4)),
                            (sbyte)_data[rec + 8], (sbyte)_data[rec + 9],
                            BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(rec + 0x0A)), BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(rec + 0x0C)),
                            BinaryPrimitives.ReadUInt16LittleEndian(_data.AsSpan(rec + 0x0E)), (sbyte)_data[rec]));
                    }
                    program.Add(new BankGrain(type, info, delay, Tone: index));
                }
                else if (type == 5 && rec + 0x10 <= _data.Length)
                    // SCREAM.IRX 0x5300: +0 volume, +4 pan, +0x0C sound index (every shipped one ≥ 0: same bank).
                    program.Add(new BankGrain(type, info, delay, Child: BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(rec + 0x0C)),
                        Volume: BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(rec)), Pan: BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(rec + 4))));
                else if (type == 4 && rec + 0x10 <= _data.Length)
                {
                    // SCREAM.IRX 0x4464: the LFO record (index, target, setting, shape, duty, depth, flags, phase, step).
                    int W(int k) => BinaryPrimitives.ReadInt32LittleEndian(_data.AsSpan(rec + 4 * k));
                    program.Add(new BankGrain(type, info, delay, Child: W(0), Volume: W(1), Pan: W(2), Extra: W(3)));
                }
                else
                    program.Add(new BankGrain(type, info, delay));
            }
            result.Add(new BankSound(_data[r], tones, program, (sbyte)_data[r + 1]));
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
            if (type != 0x0100 && type != 0x0900) continue; // not a tone grain (type byte 1 or 9)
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
