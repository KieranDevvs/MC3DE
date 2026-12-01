using System.Buffers.Binary;

namespace MC3DE.Formats.Models;

/// <summary>
/// The packing tool's type tags (placeholder vtables) differ between builds of the tool by a constant offset:
/// Atlanta, Detroit and San Diego use the base set (city root tag 0x007A0138); Tokyo (added in Remix) and the
/// vehicle packs use tags 0x488 higher (root 0x007A05C0, textures 0x007A27A8). Code compares against the base
/// constants plus <see cref="Delta"/>.
/// </summary>
public static class CityTags
{
    public const uint RootTag = 0x007A0138;

    /// <summary>Tag offset of a city resident file: its root tag (at 0x80) minus the base root tag.</summary>
    public static uint Delta(byte[] data) =>
        data.Length >= 0x84 && BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(0x80)) is var root && root - RootTag < 0x1000
            ? root - RootTag
            : 0;
}
