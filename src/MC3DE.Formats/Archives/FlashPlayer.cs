using System.Globalization;
using System.Text;

namespace MC3DE.Formats.Archives;

/// <summary>An ActionScript object: members by name (the VM's objects, vtable 0x6248B8).</summary>
public class FlashObject
{
    public readonly Dictionary<string, object?> Members = new();
    /// <summary>The player whose table and `_global` a missing name falls back to (FUN_0020C540); none for the
    /// player's own `_global` and `Math`.</summary>
    public FlashPlayer? Owner;
    public virtual object? Get(string name) => name == "this" ? this
        : Members.TryGetValue(name, out var v) ? v : Owner?.Fallback(name);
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
    /// <summary>+0x6C bit 0 playing; bits 1 / 2 the play / stop requests (FUN_005BA338 / FUN_005BA348); bit 4 CLIP_LOAD
    /// already run in this parent; bit 5 placed (cleared for every child when the timeline wraps).</summary>
    public bool Playing = true, PlayRequest, StopRequest, Loaded, Placed = true;
    public readonly SortedDictionary<int, FlashClip> Children = new();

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
        // Then the clip's variable object (+0x64, FUN_0020C540): its members, then the player's fallback.
        _ => Members.TryGetValue(name, out var v) ? v : Player.Fallback(name),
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
/// Traced: the opcodes and value rules, the clip properties and methods, the movie step (FUN_0020D210 /
/// FUN_0020F9C8 / FUN_0020D358 / FUN_0020C140), the frame records' execute / goto / stopped handlers, the children in
/// ascending depth (FUN_0020C900 / FUN_0020C8C8) and the variable lookup (FUN_0020C540).
/// </summary>
public sealed class FlashPlayer
{
    public FlashPack Pack { get; }
    public FlashClip Root { get; }
    public FlashObject Global { get; } = new();
    /// <summary>The top-level `Math` object (FUN_0020DA88) with its native `sin`.</summary>
    public FlashObject MathObject { get; } = new();
    private readonly Dictionary<int, FlashCharacter> _byId;
    /// <summary>FUN_00211720's RandomNumber LCG DAT_006157A0.</summary>
    private uint _rand;

    public FlashPlayer(FlashPack pack)
    {
        MathObject.Set("sin", new Native("sin"));
        Pack = pack;
        _byId = pack.Characters.ToDictionary(c => c.Id);
        Root = new FlashClip { Player = this, Character = new FlashCharacter(0, 0, pack.Base) };
        Tick();
    }

    /// <summary>One movie step (FUN_0020AC80 runs one per 256 / frame-rate seconds → FUN_0020B4E8 → FUN_0020D210):
    /// every clip in pre-order (the clip, then its children) runs its character's per-frame vt+0x10.</summary>
    public void Tick() => Step(Root);

    private void Step(FlashClip c)
    {
        if (c.Character.Kind is 0 or 2) SpriteFrame(c);
        foreach (var child in c.Children.Values.ToList()) Step(child);
    }

    /// <summary>FUN_0020F9C8: playing, each record of the current frame runs its vt+0x0C (place, place with events,
    /// remove, do action); stopped, its vt+0x14 (only a place-with-events record runs the CLIP_FRAME events of the
    /// clip at its depth, FUN_00213008). Then FUN_0020D358: a stop request clears playing, a play request sets it,
    /// and a playing clip steps to the next frame (vt+0x10, wrapping to 0).</summary>
    private void SpriteFrame(FlashClip c)
    {
        var frames = Pack.Frames(c.Character.Address);
        if (c.Frame < frames.Count)
            foreach (var r in frames[c.Frame].ToList())
            {
                if (c.Playing) Execute(c, r, actions: true);
                else if (r.Kind == 1 && c.Children.TryGetValue(Pack.U16(r.Address + 0x0C), out var child) && (Pack.U32(r.Address + 0x18) & 2) != 0)
                    ClipEvents(r, child, 2);
            }
        if (c.StopRequest) { c.Playing = false; c.StopRequest = false; }
        if (c.PlayRequest) { c.PlayRequest = false; c.Playing = true; }
        if (c.Playing) Goto(c, c.Frame + 1 >= c.FrameCount ? 0 : c.Frame + 1);
    }

    /// <summary>FUN_0020C140: steps forward one frame at a time to `frame` (wrapping at the end, when every child's
    /// placed bit is cleared), applying each frame's records with vt+0x10: place and remove as executed, do-action
    /// records skipped. A frame beyond the timeline is ignored.</summary>
    private void Goto(FlashClip c, int frame)
    {
        if (frame < 0 || frame >= c.FrameCount) return;
        var frames = Pack.Frames(c.Character.Address);
        for (int guard = 0; guard < 100000 && c.Frame != frame; guard++)
        {
            c.Frame++;
            if (c.Frame == c.FrameCount)
            {
                foreach (var child in c.Children.Values) child.Placed = false;
                c.Frame = 0;
            }
            if (c.Frame < frames.Count)
                foreach (var r in frames[c.Frame].ToList()) Execute(c, r, actions: false);
        }
    }

    /// <summary>FUN_00212C80: the place record's events (+0x1C count, +0x20 12-byte entries {bits, script}) whose bits
    /// meet `bit`, run on `clip`.</summary>
    private void ClipEvents(FlashRecord r, FlashClip clip, uint bit)
    {
        uint events = Pack.U32(r.Address + 0x20);
        for (int i = 0; i < (int)Pack.U32(r.Address + 0x1C) && events != 0; i++)
        {
            uint e = events + (uint)(12 * i);
            if ((Pack.U32(e) & bit) != 0 && Pack.U32(e + 4) != 0) Run(clip, Pack.U32(e + 4));
        }
    }

    /// <summary>A frame record's execute (vt+0x0C; with `actions` false, vt+0x10, which skips do-action records).
    /// Place (FUN_00212D20): an id of 0xFFFF modifies the clip at the depth; otherwise the sprite's vt+0x24
    /// FUN_0020C900 keeps the clip already at the depth or inserts a new one in depth order, and FUN_0020C0E8 sets its
    /// character (rewinding a sprite whose frame count is not above the clip's frame); the clip is marked placed.
    /// Place with events (FUN_00212F10, also its vt+0x10, so frame jumps run it): a new-character place names the
    /// clip in the parent; CLIP_LOAD runs once per parent (its flag bit 4), CLIP_FRAME each time, both from the
    /// record and also for a modify. Remove (FUN_002131A0) and do action (FUN_002130B0) as named.</summary>
    private void Execute(FlashClip c, FlashRecord r, bool actions)
    {
        switch (r.Kind)
        {
            case 0 or 1:
            {
                var p = Pack.Place(r.Address);
                FlashClip? clip = null;
                if (p.CharacterId < 0) c.Children.TryGetValue(p.Depth, out clip);
                else if (_byId.TryGetValue(p.CharacterId, out var ch))
                {
                    if (!c.Children.TryGetValue(p.Depth, out clip))
                    {
                        clip = new FlashClip { Player = this, Character = ch, Parent = c };
                        c.Children[p.Depth] = clip;
                    }
                    clip.Character = ch;
                    if (ch.Kind is 0 or 2 && clip.FrameCount != 0 && clip.FrameCount <= clip.Frame) clip.Frame = 0;
                }
                if (clip is null) break;
                clip.Placed = true;
                if (p.Matrix is not null) clip.Place = p.Matrix;
                if (p.ColorTransform is not null) clip.PlaceCx = p.ColorTransform;
                if (r.Kind == 1)
                {
                    uint name = p.CharacterId >= 0 ? Pack.U32(r.Address + 0x24) : 0;
                    if (name != 0) { clip.Name = CString(name); c.Set(clip.Name, clip); }
                    uint bits = Pack.U32(r.Address + 0x18);
                    if ((bits & 1) != 0 && !c.Loaded) { c.Loaded = true; ClipEvents(r, clip, 1); }
                    if ((bits & 2) != 0) ClipEvents(r, clip, 2);
                }
                break;
            }
            case 2:
                if (c.Children.TryGetValue(Pack.U16(r.Address + 2), out var gone)) { c.Children.Remove(Pack.U16(r.Address + 2)); gone.Placed = false; }
                break;
            case 3:
                if (actions) Run(c, Pack.U32(r.Address + 0x0C));
                break;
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
        float f => f == (int)f ? ((int)f).ToString(CultureInfo.InvariantCulture) : ((double)f).ToString("F6", CultureInfo.InvariantCulture),
        _ => "",
    };
    private static bool IsString(object? v) => v is string;

    private object? Member(object? obj, string name) => obj switch
    {
        FlashObject o => o.Get(name),
        string s when name == "length" => s.Length,
        _ => null,
    };

    /// <summary>A native function value (tag 6) of the top-level helpers (FUN_0020DA88).</summary>
    public sealed record Native(string Name);

    /// <summary>NewObject with a top-level constructor: `Array` (FUN_0020D6F8), `Sound` (FUN_0020D8E0: `attachSound`,
    /// `start`, `stop`; front-end sound is not played), `Color` (FUN_0020DA10: `setRGB` and `_target`).</summary>
    /// <summary>FUN_0020C540 past an object's own members: the top-level table DAT_0070F1A0 (`Math`, `_global`; the
    /// constructors are reached through NewObject), then `_global`'s members.</summary>
    public object? Fallback(string name) => name switch
    {
        "Math" => MathObject,
        "_global" => Global,
        _ => Global.Members.GetValueOrDefault(name),
    };

    private FlashObject Construct(string name, List<object?> args)
    {
        var o = new FlashObject { Owner = this };
        switch (name)
        {
            case "Array":
                o.Set("length", args.Count);
                for (int i = 0; i < args.Count; i++) o.Set(i.ToString(CultureInfo.InvariantCulture), args[i]);
                break;
            case "Sound":
                foreach (var m in new[] { "attachSound", "start", "stop" }) o.Set(m, new Native(m));
                break;
            case "Color":
                o.Set("setRGB", new Native("setRGB"));
                o.Set("_target", args.FirstOrDefault());
                break;
        }
        return o;
    }

    private object? CallMethod(object? obj, string name, List<object?> args)
    {
        if (obj is FlashObject fo && fo.Get(name) is Native native)
        {
            switch (native.Name)
            {
                case "sin": return MathF.Sin(ToFloat(args.FirstOrDefault()));
                case "setRGB":
                    // FUN_0020D990: the target's +0x4C / +0x4D / +0x4E = the low / middle / high bytes (the reverse of
                    // the textColor property's order).
                    if (fo.Get("_target") is FlashClip t)
                    {
                        int v = ToInt(args.FirstOrDefault());
                        t.TextColor = (v & 0xFF) << 16 | (v & 0xFF00) | ((v >> 16) & 0xFF);
                    }
                    return null;
                default: return null;
            }
        }
        if (obj is not FlashClip c) return null;
        int Frame() => ToInt(args.FirstOrDefault()) - 1;
        switch (name)
        {
            case "gotoAndPlay": Goto(c, Frame()); c.PlayRequest = true; break;
            case "gotoAndStop": Goto(c, Frame()); c.StopRequest = true; break;
            case "play": c.PlayRequest = true; break;
            case "stop": c.StopRequest = true; break;
            case "nextFrame": Goto(c, c.Frame + 1 >= c.FrameCount ? 0 : c.Frame + 1); break;
            case "prevFrame": Goto(c, c.Frame == 0 ? c.FrameCount - 1 : c.Frame - 1); break;
        }
        return null;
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
                case 0x04: Goto(clip, clip.Frame + 1 >= clip.FrameCount ? 0 : clip.Frame + 1); break;
                case 0x05: Goto(clip, clip.Frame == 0 ? clip.FrameCount - 1 : clip.Frame - 1); break;
                case 0x06: clip.PlayRequest = true; break;
                case 0x07: clip.StopRequest = true; break;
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
                    string cname = ToText(Pop());
                    int n = ToInt(Pop());
                    var cargs = new List<object?>();
                    for (int i = 0; i < n; i++) cargs.Add(Pop());
                    Push(Construct(cname, cargs));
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
                    Push(CallMethod(obj, n, args));
                    break;
                }
                case 0x60: { int b = ToInt(Pop()), x = ToInt(Pop()); Push(x & b); break; }
                case 0x61: { int b = ToInt(Pop()), x = ToInt(Pop()); Push(x | b); break; }
                case 0x62: { int b = ToInt(Pop()), x = ToInt(Pop()); Push(x ^ b); break; }
                case 0x63: { int b = ToInt(Pop()), x = ToInt(Pop()); Push(x << (b & 31)); break; }
                case 0x64: { int b = ToInt(Pop()), x = ToInt(Pop()); Push(x >> (b & 31)); break; }
                case 0x65: { int b = ToInt(Pop()), x = ToInt(Pop()); Push((int)((uint)x >> (b & 31))); break; }
                case 0x67: { var b = Pop(); var x = Pop(); Push(IsString(x) || IsString(b) ? string.CompareOrdinal(ToText(x), ToText(b)) > 0 : ToFloat(x) > ToFloat(b)); break; }
                case 0x81: Goto(clip, Pack.U16(body)); break;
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
