using System.Buffers.Binary;
using System.Text;

namespace MC3DE.Formats.Archives;

/// <summary>One file on the disc: its layer, path (forward slashes), absolute sector and size.</summary>
public sealed record IsoEntry(int Layer, string Path, long Lba, long Size);

/// <summary>
/// Reads a PS2 disc image, including dual-layer (DVD-9) discs where each layer carries its own ISO 9660 volume.
/// Layer 0's Primary Volume Descriptor gives its size in sectors (L0); layer 1 starts at sector L0 - 16 and every
/// sector number in its filesystem counts from there. Same logic as <c>tools/iso/ps2iso.py</c>.
/// </summary>
public sealed class Ps2Iso : IDisposable
{
    public const int Sector = 2048;
    private readonly FileStream _f;
    public IReadOnlyList<IsoEntry> Entries { get; }

    private Ps2Iso(FileStream f, IReadOnlyList<IsoEntry> entries) { _f = f; Entries = entries; }

    public static Ps2Iso Open(string path)
    {
        var f = File.OpenRead(path);
        try
        {
            var entries = new List<IsoEntry>();
            long discSectors = f.Length / Sector;
            var l0 = ReadPvd(f, 0) ?? throw new InvalidDataException("No ISO 9660 volume found at sector 16: not a disc image.");
            Walk(f, 0, l0.Root, l0.RootSize, "", 0, entries);
            if (discSectors > l0.Space && ReadPvd(f, l0.Space - 16) is { } l1)
                Walk(f, l0.Space - 16, l1.Root, l1.RootSize, "", 1, entries);
            return new Ps2Iso(f, entries);
        }
        catch
        {
            f.Dispose();
            throw;
        }
    }

    public IsoEntry? Find(string path) =>
        Entries.FirstOrDefault(e => e.Path.Equals(path, StringComparison.OrdinalIgnoreCase));

    public byte[] Read(IsoEntry e)
    {
        var buf = new byte[e.Size];
        _f.Position = e.Lba * Sector;
        _f.ReadExactly(buf);
        return buf;
    }

    /// <summary>Copies a file to <paramref name="dest"/> in chunks (the largest files are several GB).</summary>
    public void CopyTo(IsoEntry e, Stream dest, Action<long>? progress = null)
    {
        _f.Position = e.Lba * Sector;
        var buf = new byte[8 << 20];
        long left = e.Size;
        while (left > 0)
        {
            int n = _f.Read(buf, 0, (int)Math.Min(buf.Length, left));
            if (n == 0) throw new EndOfStreamException($"Image ended early while reading {e.Path}.");
            dest.Write(buf, 0, n);
            left -= n;
            progress?.Invoke(n);
        }
    }

    public void Dispose() => _f.Dispose();

    private sealed record Pvd(long Space, long Root, long RootSize);

    private static Pvd? ReadPvd(FileStream f, long baseSector)
    {
        var pvd = new byte[Sector];
        f.Position = (baseSector + 16) * Sector;
        if (f.Read(pvd) != Sector || pvd[0] != 1 || Encoding.ASCII.GetString(pvd, 1, 5) != "CD001") return null;
        uint U(int o) => BinaryPrimitives.ReadUInt32LittleEndian(pvd.AsSpan(o));
        return new Pvd(U(80), U(156 + 2), U(156 + 10));
    }

    private static void Walk(FileStream f, long baseSector, long lba, long size, string prefix, int layer, List<IsoEntry> output)
    {
        var data = new byte[size];
        f.Position = (baseSector + lba) * Sector;
        f.ReadExactly(data);
        int pos = 0;
        while (pos < data.Length)
        {
            int n = data[pos];
            if (n == 0) { pos = (pos / Sector + 1) * Sector; continue; }   // records never span sectors
            var rec = data.AsSpan(pos, n);
            pos += n;
            uint ext = BinaryPrimitives.ReadUInt32LittleEndian(rec[2..]), len = BinaryPrimitives.ReadUInt32LittleEndian(rec[10..]);
            byte flags = rec[25];
            var nameBytes = rec.Slice(33, rec[32]);
            if (nameBytes.Length == 1 && nameBytes[0] <= 1) continue;   // "." and ".."
            string name = Encoding.ASCII.GetString(nameBytes).Split(';')[0];
            string path = prefix.Length > 0 ? $"{prefix}/{name}" : name;
            if ((flags & 2) != 0) Walk(f, baseSector, ext, len, path, layer, output);
            else output.Add(new IsoEntry(layer, path, baseSector + ext, len));
        }
    }
}

/// <summary>
/// Checks that a disc is the one this port is reversed from: Midnight Club 3: DUB Edition Remix, PAL, SLES-53717
/// (SYSTEM.CNF <c>BOOT2 = cdrom0:\SLES_537.17;1</c>, VER 1.01), identified by the SHA-1 of its executable.
/// Every address, offset and data layout in the docs comes from that executable, so other regions (NTSC-U,
/// the original non-Remix releases) and other builds are rejected rather than half-supported (P-09).
/// </summary>
public static class DiscCheck
{
    public const string Executable = "SLES_537.17";
    public const string ExecutableSha1 = "823084fd6953f6e99e077858c6ef10217d16b646";

    /// <summary>The executable named by SYSTEM.CNF's BOOT2 line (e.g. "SLES_537.17"), or null.</summary>
    public static string? BootExecutable(string systemCnf)
    {
        foreach (var raw in systemCnf.Split('\n'))
        {
            var line = raw.Trim();
            if (!line.StartsWith("BOOT2", StringComparison.OrdinalIgnoreCase)) continue;
            int eq = line.IndexOf('=');
            if (eq < 0) return null;
            string v = line[(eq + 1)..].Trim();
            int colon = v.IndexOf(':');
            if (colon >= 0) v = v[(colon + 1)..];
            v = v.TrimStart('\\', '/');
            int semi = v.IndexOf(';');
            return semi >= 0 ? v[..semi] : v;
        }
        return null;
    }

    /// <summary>Null when the disc is supported, else a message explaining why not.</summary>
    public static string? Problem(string? systemCnf, Func<string, byte[]?> readFile)
    {
        if (systemCnf is null) return "No SYSTEM.CNF on the disc: this is not a PlayStation 2 game disc.";
        string? boot = BootExecutable(systemCnf);
        if (boot is null) return "SYSTEM.CNF has no BOOT2 line: this is not a PlayStation 2 game disc.";
        if (!boot.Equals(Executable, StringComparison.OrdinalIgnoreCase))
        {
            string region = boot.ToUpperInvariant() switch
            {
                var b when b.StartsWith("SLUS") || b.StartsWith("SCUS") => "an NTSC-U (North American) disc",
                var b when b.StartsWith("SLPM") || b.StartsWith("SLPS") || b.StartsWith("SCPS") => "an NTSC-J (Japanese) disc",
                var b when b.StartsWith("SLES") || b.StartsWith("SCES") => "a different PAL disc",
                _ => "a different disc",
            };
            return $"This is {region} ({boot}). Only Midnight Club 3: DUB Edition Remix, PAL (SLES-53717) is supported: "
                 + "the port is reversed from that executable, and other regions and builds differ in code and data.";
        }
        var elf = readFile(boot);
        if (elf is null) return $"SYSTEM.CNF boots {boot}, but that file is missing from the disc.";
        string sha = Convert.ToHexStringLower(System.Security.Cryptography.SHA1.HashData(elf));
        if (sha != ExecutableSha1)
            return $"{boot} has SHA-1 {sha}, expected {ExecutableSha1}: this is a different build or a modified disc. "
                 + "Only the original SLES-53717 release is supported.";
        return null;
    }
}
