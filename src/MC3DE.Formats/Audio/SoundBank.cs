using System.Buffers.Binary;

namespace MC3DE.Formats.Audio;

/// <summary>One sound in a bank: a PS-ADPCM range in the bank's data region.</summary>
/// <param name="Looping">True if the sample has loop flags (engines, ambience).</param>
public sealed record BankSample(int Index, int Offset, int Length, bool Looping);

/// <summary>
/// A sound-effect bank (.bnk in BANKS.DAT).
/// <code>
/// 0x00 u32 3, u32 2, u32 0x18 (offset of "SBlk" table), u32 ?, u32 dataOffset, u32 dataSize
/// 0x18 "SBlk" sample table (per-sample parameters; pitch/rate field not yet identified)
/// dataOffset: PS-ADPCM samples back to back; each ends with a frame whose flags byte has bit 0 set
///             (1 = end, 3 = loop end, 7 = end/silent). Flag 6 marks a loop start, 2 a loop body frame.
/// </code>
/// Samples are split at end flags. Across all banks: ~2,574 looping and ~787 one-shot samples.
/// </summary>
public sealed class SoundBank
{
    private readonly byte[] _data;
    public int DataOffset { get; }
    public int DataSize { get; }
    public IReadOnlyList<BankSample> Samples { get; }

    public SoundBank(byte[] data)
    {
        if (data.Length < 0x18 || BinaryPrimitives.ReadUInt32LittleEndian(data) != 3)
            throw new InvalidDataException("Not a sound bank.");
        _data = data;
        DataOffset = BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(16));
        DataSize = Math.Min(BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(20)), data.Length - DataOffset);
        if (DataOffset <= 0 || DataSize < 0) throw new InvalidDataException("Bad bank data region.");

        var samples = new List<BankSample>();
        int start = 0;
        bool looping = false;
        for (int f = 0; f + 16 <= DataSize; f += 16)
        {
            byte flags = data[DataOffset + f + 1];
            if ((flags & 2) != 0) looping = true;
            if ((flags & 1) != 0)
            {
                samples.Add(new BankSample(samples.Count, start, f + 16 - start, looping));
                start = f + 16;
                looping = false;
            }
        }
        if (start < DataSize) samples.Add(new BankSample(samples.Count, start, DataSize - start, looping));
        Samples = samples;
    }

    public short[] Decode(BankSample s) => PsAdpcm.Decode(_data.AsSpan(DataOffset + s.Offset, s.Length));
}
