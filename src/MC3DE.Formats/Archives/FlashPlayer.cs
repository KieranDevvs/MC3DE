using System.Globalization;
using System.Text;

namespace MC3DE.Formats.Archives;

/// <summary>An ActionScript object: members by name (the VM's objects, vtable 0x6248B8).</summary>
public class FlashObject
{
    public readonly Dictionary<string, object?> Members = new();
    public virtual object? Get(string name) => Members.GetValueOrDefault(name);
    public virtual void Set(string name, object? value) => Members[name] = value;
}

/// <summary>A clip instance (docs/formats/flash.md "Clip instances") with its timeline and children.</summary>
public sealed class FlashClip : FlashObject
{
    public required FlashPlayer Player;
    public required FlashCharacter Character;
    public FlashClip? Parent;
    public string? Name;
    /// <summary>+0x08 the place matrix (a, b, c, d, tx, ty) and +0x38 the place colour transform.</summary>
    public float[] Place = FlashRaster.Identity;
    public byte[] PlaceCx = [64, 64, 64, 64, 0, 0, 0, 0];
    /// <summary>`_x`, `_y`, `_xscale`, `_yscale`, `_rotation` (u16 degrees), the alpha byte, `textColor`, `text`.</summary>
    public float X, Y, XScale = 100, YScale = 100;
    public int Rotation;
    public byte Alpha = 255;
    public int TextColor = 0xFFFFFF;
    public string? Text;
    public int Frame;
    public bool Playing = true;
    public readonly SortedDictionary<int, FlashClip> Children = new();
    /// <summary>Place-record clip events: (event bits, script).</summary>
    public List<(uint Bits, uint Code)> Events = new();

    public int FrameCount => Character.Kind == 2 || Character.Kind == 0 ? Player.Pack.U16(Character.Address + 8) : 1;

    public override object? Get(string name) => name switch
    {
        "this" => this,
        "_root" => Player.Root,
        "_global" => Player.Global,
        "textColor" => TextColor,
        "_parent" => Parent ?? this,
        "_x" => X,
        "_y" => Y,
        "_xscale" => XScale,
        "_yscale" => YScale,
        "_alpha" => Alpha * 100f / 255f,
        "_rotation" => (float)Rotation,
        _ => base.Get(name),
    };

    public override void Set(string name, object? value)
    {
        switch (name)
        {
            case "_x": X = FlashPlayer.ToFloat(value); break;
            case "_y": Y = FlashPlayer.ToFloat(value); break;
            case "_xscale": XScale = FlashPlayer.ToFloat(value); break;
            case "_yscale": YScale = FlashPlayer.ToFloat(value); break;
            case "text": Text = FlashPlayer.ToText(value); break;
            case "_alpha": Alpha = (byte)(FlashPlayer.ToInt(value) * 0xFF / 100); break;
            case "textColor": TextColor = FlashPlayer.ToInt(value) & 0xFFFFFF; break;
            case "_rotation": Rotation = (ushort)(FlashPlayer.ToInt(value) % 360); break;
            default: base.Set(name, value); break;
        }
    }
}

/// <summary>
/// A preview player for a Flash pack: clips, timelines and the ActionScript VM FUN_00211720 (docs/formats/flash.md).
/// Traced: the opcodes and value rules, the clip properties and methods, place / remove records, clip events and
/// instance names. Preview choices (not traced): one tick advances every playing clip by a frame, looping at its end,
/// then runs the CLIP_FRAME events and the frame actions in tree order; going back in a timeline replays it from
/// frame 0; the `Sound` / `Color` / `Math` / `Array` objects are not provided.
/// </summary>
public sealed class FlashPlayer
{
    public FlashPack Pack { get; }
    public FlashClip Root { get; }
    public FlashObject Global { get; } = new();
    private readonly Dictionary<int, FlashCharacter> _byId;
    private readonly List<(FlashClip Clip, uint Code)> _actions = new();
    /// <summary>FUN_00211720's RandomNumber LCG DAT_006157A0.</summary>
    private uint _rand;

    public FlashPlayer(FlashPack pack)
    {
        Pack = pack;
        _byId = pack.Characters.ToDictionary(c => c.Id);
        Root = new FlashClip { Player = this, Character = new FlashCharacter(0, 0, pack.Base) };
        ApplyFrame(Root, 0);
        RunQueued();
    }

    /// <summary>Advances one frame.</summary>
    public void Tick()
    {
        Advance(Root);
        Events(Root, 2);
        RunQueued();
    }

    private void Advance(FlashClip c)
    {
        if (c.Playing && c.FrameCount > 1) Goto(c, (c.Frame + 1) % c.FrameCount);
        foreach (var child in c.Children.Values.ToList()) Advance(child);
    }

    private void Events(FlashClip c, uint bit)
    {
        foreach (var (bits, code) in c.Events)
            if ((bits & bit) != 0) Run(c, code);
        foreach (var child in c.Children.Values.ToList()) Events(child, bit);
    }

    private void Goto(FlashClip c, int frame)
    {
        frame = Math.Clamp(frame, 0, Math.Max(0, c.FrameCount - 1));
        if (frame < c.Frame)
        {
            c.Children.Clear();
            for (int f = 0; f <= frame; f++) ApplyFrame(c, f);
        }
        else
            for (int f = c.Frame + 1; f <= frame; f++) ApplyFrame(c, f);
        c.Frame = frame;
    }

    private void ApplyFrame(FlashClip c, int f)
    {
        if (c.Character.Kind is not (0 or 2)) return;
        var frames = Pack.Frames(c.Character.Address);
        if (f >= frames.Count) return;
        foreach (var r in frames[f])
        {
            switch (r.Kind)
            {
                case 0 or 1:
                {
                    var p = Pack.Place(r.Address);
                    if (p.CharacterId < 0)
                    {
                        if (c.Children.TryGetValue(p.Depth, out var e))
                        {
                            if (p.Matrix is not null) e.Place = p.Matrix;
                            if (p.ColorTransform is not null) e.PlaceCx = p.ColorTransform;
                        }
                        break;
                    }
                    if (!_byId.TryGetValue(p.CharacterId, out var ch)) break;
                    var child = new FlashClip { Player = this, Character = ch, Parent = c, Place = p.Matrix ?? FlashRaster.Identity };
                    if (p.ColorTransform is not null) child.PlaceCx = p.ColorTransform;
                    c.Children[p.Depth] = child;
                    if (r.Kind == 1)
                    {
                        uint name = Pack.U32(r.Address + 0x24);
                        if (name != 0) { child.Name = CString(name); c.Set(child.Name, child); }
                        uint events = Pack.U32(r.Address + 0x20);
                        for (int i = 0; i < (int)Pack.U32(r.Address + 0x1C) && events != 0; i++)
                        {
                            uint e = events + (uint)(12 * i);
                            if (Pack.U32(e + 4) != 0) child.Events.Add((Pack.U32(e), Pack.U32(e + 4)));
                        }
                    }
                    ApplyFrame(child, 0);
                    // FUN_00212F10: CLIP_LOAD runs once when the clip is placed.
                    foreach (var (bits, code) in child.Events)
                        if ((bits & 1) != 0) _actions.Add((child, code));
                    break;
                }
                case 2:
                    c.Children.Remove(Pack.U16(r.Address + 2));
                    break;
                case 3:
                    _actions.Add((c, Pack.U32(r.Address + 0x0C)));
                    break;
            }
        }
    }

    private void RunQueued()
    {
        for (int guard = 0; guard < 4096 && _actions.Count > 0; guard++)
        {
            var (clip, code) = _actions[0];
            _actions.RemoveAt(0);
            Run(clip, code);
        }
    }

    private string CString(uint a)
    {
        var b = new List<byte>();
        while (Pack.U8(a) != 0 && b.Count < 4096) b.Add(Pack.U8(a++));
        return Encoding.UTF8.GetString(b.ToArray());
    }

    // Value conversions (FUN_0020E778 / FUN_0020E700 / FUN_0020E5D8 / FUN_0020E800). Numbers are int (tag 3) or float
    // (tag 4); undefined is null.
    public static float ToFloat(object? v) => v switch
    {
        float f => f, int i => i, bool b => b ? 1 : 0,
        string s => float.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture, out var f) ? f : 0,
        _ => 0,
    };
    public static int ToInt(object? v) => v switch { int i => i, float f => (int)f, bool b => b ? 1 : 0, string s => (int)ToFloat(s), _ => 0 };
    public static bool ToBool(object? v) => v switch { bool b => b, int i => i != 0, float f => f != 0, string s => s.Length > 0, null => false, _ => true };
    public static string ToText(object? v) => v switch
    {
        string s => s, int i => i.ToString(CultureInfo.InvariantCulture), bool b => b ? "true" : "false",
        float f => f == (int)f ? ((int)f).ToString(CultureInfo.InvariantCulture) : f.ToString("0.######", CultureInfo.InvariantCulture),
        _ => "",
    };
    private static bool IsString(object? v) => v is string;

    private object? Member(object? obj, string name) => obj switch
    {
        FlashObject o => o.Get(name),
        string s when name == "length" => s.Length,
        _ => null,
    };

    private void CallMethod(object? obj, string name, List<object?> args)
    {
        if (obj is not FlashClip c) return;
        int Frame() => ToInt(args.FirstOrDefault()) - 1;
        switch (name)
        {
            case "gotoAndPlay": Goto(c, Frame()); c.Playing = true; break;
            case "gotoAndStop": Goto(c, Frame()); c.Playing = false; break;
            case "play": c.Playing = true; break;
            case "stop": c.Playing = false; break;
            case "nextFrame": Goto(c, c.Frame + 1); c.Playing = false; break;
            case "prevFrame": Goto(c, c.Frame - 1); c.Playing = false; break;
        }
    }

    /// <summary>FUN_00211720: runs a script (u16 prefix, then actions) with `clip` as `this`.</summary>
    public void Run(FlashClip clip, uint code)
    {
        var stack = new List<object?>();
        var pool = new List<string>();
        var regs = new object?[256];
        object? Pop() { if (stack.Count == 0) return null; var v = stack[^1]; stack.RemoveAt(stack.Count - 1); return v; }
        void Push(object? v) => stack.Add(v);
        uint a = code + 2;
        for (int budget = 9999; budget > 0; budget--)
        {
            int op = Pack.U8(a);
            if (op == 0) return;
            int len = 0;
            uint body = a + 1;
            if ((op & 0x80) != 0) { len = Pack.U16(a + 1); body = a + 3; }
            uint next = body + (uint)len;
            switch (op)
            {
                case 0x04: Goto(clip, clip.Frame + 1); clip.Playing = false; break;
                case 0x05: Goto(clip, clip.Frame - 1); clip.Playing = false; break;
                case 0x06: clip.Playing = true; break;
                case 0x07: clip.Playing = false; break;
                case 0x0A: case 0x0B: case 0x0C: case 0x0D:
                {
                    var b = Pop(); var x = Pop();
                    if (op is 0x0A or 0x0B && x is int xi && b is int bi) Push(op == 0x0A ? xi + bi : xi - bi);
                    else
                    {
                        float fx = ToFloat(x), fb = ToFloat(b);
                        Push(op switch { 0x0A => fx + fb, 0x0B => fx - fb, 0x0C => fx * fb, _ => fb == 0 ? "#ERROR#" : fx / fb });
                    }
                    break;
                }
                case 0x0E: { var b = Pop(); var x = Pop(); Push(MathF.Abs(ToFloat(b) - ToFloat(x)) < 1e-5f); break; }
                case 0x0F: { var b = Pop(); var x = Pop(); Push(ToFloat(x) < ToFloat(b)); break; }
                case 0x10: { var b = Pop(); var x = Pop(); Push(ToBool(b) && ToBool(x)); break; }
                case 0x11: { var b = Pop(); var x = Pop(); Push(ToBool(b) || ToBool(x)); break; }
                case 0x12: Push(!ToBool(Pop())); break;
                case 0x13: { var b = Pop(); var x = Pop(); Push(ToText(b) == ToText(x)); break; }
                case 0x14: case 0x31: Push(Encoding.UTF8.GetByteCount(ToText(Pop()))); break;
                case 0x15: case 0x35:
                {
                    int count = ToInt(Pop()), index = ToInt(Pop());
                    string s = ToText(Pop());
                    Push(index >= 0 && index < s.Length ? s.Substring(index, Math.Min(count, s.Length - index)) : "");
                    break;
                }
                case 0x17: case 0x26: Pop(); break;
                case 0x18: Push(ToInt(Pop())); break;
                case 0x1C: { string n = ToText(Pop()); Push(clip.Get(n)); break; }
                case 0x1D: case 0x3C: { var v = Pop(); clip.Set(ToText(Pop()), v); break; }
                case 0x21: { var b = Pop(); var x = Pop(); Push(ToText(x) + ToText(b)); break; }
                case 0x29: { var b = Pop(); var x = Pop(); Push(string.CompareOrdinal(ToText(x), ToText(b)) < 0); break; }
                case 0x30:
                {
                    int n = ToInt(Pop());
                    _rand = _rand * 0x343FD + 0x269EC3;
                    Push(n == 0 ? 0 : (int)(_rand >> 16) % n);
                    break;
                }
                case 0x32: case 0x36: { string s = ToText(Pop()); Push(s.Length > 0 ? (int)s[0] : 0); break; }
                case 0x33: case 0x37: Push(((char)(ToInt(Pop()) & 0xFF)).ToString()); break;
                case 0x34: Push(0); break;
                case 0x3F: { int b = ToInt(Pop()), x = ToInt(Pop()); Push(b == 0 ? 0f : (float)(x % b)); break; }
                case 0x40:
                {
                    Pop();
                    int n = ToInt(Pop());
                    for (int i = 0; i < n; i++) Pop();
                    Push(new FlashObject());
                    break;
                }
                case 0x41: { var v = Pop(); clip.Set(ToText(Pop()), v); break; }
                case 0x44:
                {
                    var v = Pop();
                    Push(v switch { string => "string", int or float => "number", FlashObject => "object", bool => "boolean", _ => "undefined" });
                    break;
                }
                case 0x47:
                {
                    var b = Pop(); var x = Pop();
                    Push(IsString(x) || IsString(b) ? ToText(x) + ToText(b) : ToFloat(x) + ToFloat(b));
                    break;
                }
                case 0x48: { var b = Pop(); var x = Pop(); Push(IsString(x) || IsString(b) ? string.CompareOrdinal(ToText(x), ToText(b)) < 0 : ToFloat(x) < ToFloat(b)); break; }
                case 0x49:
                {
                    var b = Pop(); var x = Pop();
                    if (IsString(x) || IsString(b)) Push(ToText(x) == ToText(b));
                    else if (x is float || b is float) Push(ToFloat(x) == ToFloat(b));
                    else if (x is int || b is int) Push(ToInt(x) == ToInt(b));
                    else Push(true); // FUN_00211720: two non-numeric, non-string values compare equal
                    break;
                }
                case 0x4C: { var v = Pop(); Push(v); Push(v); break; }
                case 0x4D: { var b = Pop(); var x = Pop(); Push(b); Push(x); break; }
                case 0x4E: { string n = ToText(Pop()); Push(Member(Pop(), n)); break; }
                case 0x4F: { var v = Pop(); string n = ToText(Pop()); if (Pop() is FlashObject o) o.Set(n, v); break; }
                case 0x50: Push(ToFloat(Pop()) + 1); break;
                case 0x51: Push(ToFloat(Pop()) - 1); break;
                case 0x52:
                {
                    string n = ToText(Pop());
                    var obj = Pop();
                    int count = ToInt(Pop());
                    var args = new List<object?>();
                    for (int i = 0; i < count; i++) args.Add(Pop());
                    CallMethod(obj, n, args);
                    Push(null);
                    break;
                }
                case 0x60: { int b = ToInt(Pop()), x = ToInt(Pop()); Push(x & b); break; }
                case 0x61: { int b = ToInt(Pop()), x = ToInt(Pop()); Push(x | b); break; }
                case 0x62: { int b = ToInt(Pop()), x = ToInt(Pop()); Push(x ^ b); break; }
                case 0x63: { int b = ToInt(Pop()), x = ToInt(Pop()); Push(x << (b & 31)); break; }
                case 0x64: { int b = ToInt(Pop()), x = ToInt(Pop()); Push(x >> (b & 31)); break; }
                case 0x65: { int b = ToInt(Pop()), x = ToInt(Pop()); Push((int)((uint)x >> (b & 31))); break; }
                case 0x67: { var b = Pop(); var x = Pop(); Push(IsString(x) || IsString(b) ? string.CompareOrdinal(ToText(x), ToText(b)) > 0 : ToFloat(x) > ToFloat(b)); break; }
                case 0x81: Goto(clip, Pack.U16(body)); clip.Playing = false; break;
                case 0x88:
                {
                    pool.Clear();
                    int count = Pack.U16(body);
                    uint p = body + 2;
                    for (int i = 0; i < count; i++) { var s = CString(p); pool.Add(s); p += (uint)Encoding.UTF8.GetByteCount(s) + 1; }
                    break;
                }
                case 0x96:
                {
                    uint p = body;
                    while (p < next)
                    {
                        int type = Pack.U8(p++);
                        switch (type)
                        {
                            case 0: { var s = CString(p); p += (uint)Encoding.UTF8.GetByteCount(s) + 1; Push(s); break; }
                            case 1: Push(Pack.F32(p)); p += 4; break;
                            case 2: case 3: Push(0); break; // FUN_00211720 pushes an integer 0 for null / undefined
                            case 4: Push(regs[Pack.U8(p)]); p += 1; break;
                            case 5: Push(Pack.U8(p) != 0); p += 1; break;
                            case 6: Push((float)BitConverter.Int64BitsToDouble((long)((ulong)Pack.U32(p) << 32 | Pack.U32(p + 4)))); p += 8; break;
                            case 7: Push((int)Pack.U32(p)); p += 4; break;
                            case 8: { int i = Pack.U8(p); p += 1; Push(i < pool.Count ? pool[i] : null); break; }
                            case 9: { int i = Pack.U16(p); p += 2; Push(i < pool.Count ? pool[i] : null); break; }
                            default: p = next; break;
                        }
                    }
                    break;
                }
                case 0x99: next = (uint)(next + (short)Pack.U16(body)); break;
                case 0x9D: if (ToBool(Pop())) next = (uint)(next + (short)Pack.U16(body)); break;
            }
            a = next;
        }
    }
}
