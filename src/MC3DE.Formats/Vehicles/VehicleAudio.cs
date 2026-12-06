using System.Buffers.Binary;
using System.Text;

namespace MC3DE.Formats.Vehicles;

/// <summary>One piece of a curve: y = A·x² + B·x + C for x up to <see cref="EndX"/>.</summary>
public sealed record CurveSegment(float EndX, float A, float B, float C);

/// <summary>
/// A tune curve (pack tag 0x79E730; code FUN_00204xxx in SLES_537.17):
/// +0x04 MinX, +0x08 MinY, +0x0C MaxX, +0x10 MaxY, +0x14 count, +0x18 → count x 0x24-byte segments
/// (x0, y0, x1, y1, x2 = end X at +0x10, y2, then a, b, c at +0x18/+0x1C/+0x20).
/// </summary>
public sealed record AudioCurve(float MinX, float MinY, float MaxX, float MaxY, IReadOnlyList<CurveSegment> Segments);

/// <summary>An engine-sound sample range: plays between Min and Max RPM, at native pitch at Mid RPM.</summary>
public sealed record EngineSample(string Name, float MinRpm, float MaxRpm, float MidRpm);

/// <summary>
/// An engine-audio object (pack tag 0x7A1DF0; registration FUN_0056F1A0 + FUN_002EC328). The Engine and Exhaust
/// sounds of a car each use one. See docs/formats/audio.md "Engine sound model".
/// </summary>
public sealed record EngineAudio(
    string Bank, float MinRpmRec, float MaxRpmRec, float NearDist, float FarDist, IReadOnlyList<EngineSample> Samples,
    float WarbleMinRpm, float WarbleMaxRpm, float WarbleMinRpmDelta, float WarbleMinVolDelta, float WarbleMaxRpmDelta,
    float WarbleMaxVolDelta, float WarbleReverseMaxRpmDelta, float WarbleReversePeriodRate, float BoostMixPercent,
    float BoostMixRate, int HighPitchCurveEngageGear, string EngineRevSound,
    AudioCurve? VolumeCurve, AudioCurve? PitchCurve, AudioCurve? HighPitchCurve, AudioCurve? UpShiftCurve, AudioCurve? DownShiftCurve);

/// <summary>
/// Per-upgrade-level mixing parameters (pack tag 0x7A1A80). The names in SLES_537.17's string table (0x648B03..)
/// have no direct code references; each is matched to its offset by how vehAudio code (FUN_002D0xxx) uses it.
/// </summary>
public sealed record VehicleAudioParams(
    float ExhaustMixBoost, float ExhaustMixBoostOne, float EngineVolDefault, float EngineMaxGain,
    float EnginePostUpShiftMaxGain, float EnginePostDownShiftMaxGain, float TurboApproachRate, float RevTimeMin,
    float RevTimeMax, float IdealRpmBlend, float ShiftMixDuration, float PostUpShiftMixDuration,
    float PostDownShiftMixDuration, float ExhaustIdleCutoff, float ThrottleApproach, float NormalizedRpmApproach,
    float TurboAttenuationPct, float TurboVolDefault, float TurboMaxGain, float WheeliePitchBoost,
    int IdleRpmMode, int MaxRpmMode, int LastGearRpmMode);

public sealed record VehicleAudioLevel(EngineAudio Engine, EngineAudio Exhaust, VehicleAudioParams Params);

/// <summary>
/// Tyre sounds (audWheel, pack tag 0x7B0940; registration FUN_00570D70, runtime vtable 0x635110). Same fields as
/// tune/vehicle/wheel.audwheel. Picked by tyre upgrade level (vehAudio +0x30[3], FUN_002D2418).
/// </summary>
public sealed record WheelAudio(
    string SkidSample, string TireChirpSample, string BurnoutPreSample, string BurnoutPostSample,
    float MasterVolume, float SkidStartPitch, float SkidEndPitch, float[] SquealEnvelope, float SquealFrequencyMultiplier,
    float ThresholdRpm, float ThresholdSpeed, float SkidTwoWheelPitch, float SkidTwoWheelVolume,
    string SuspensionSoundHard, string SuspensionSoundSoft, float SoftThresholdVelocity, float HardThresholdVelocity,
    float SurfStartVol, float SurfEndVol, float SurfStartPitch, float SurfEndPitch, float SurfFreqMultiplier, float SurfVolMultiplier);

/// <summary>
/// A car's vehAudio record (vehicle pack tag 0x7A1A28): +0x0C u8 "single level" flag, +0x2C rev curve,
/// +0x6C[5] Engine, +0x80[5] Exhaust, +0x94[5] params, indexed by upgrade level (FUN_002D23A8).
/// Pointers in vehicle packs rebase via word 0 (the address of file offset 0x80).
/// </summary>
/// <summary>One impact tier (0x34 bytes): MinVolume +0, MaxVolume +4, MaxForce +8, Near/FarDistance +0xC/+0x10, SoundName +0x14.</summary>
public sealed record ImpactTier(string SoundName, float MinVolume, float MaxVolume, float MaxForce, float NearDistance, float FarDistance);

/// <summary>
/// Collision sounds (audImpact, pack tag 0x7ADED0, registration FUN_0044EC80, runtime vtable 0x632A80):
/// +0x04 ExplodeSound, +0x24 ScrapeSound, +0x44 → Small/Medium/Large tiers. Tier names without a bank use the
/// "Impacts_1" bank (FUN_0044E1E8 formats "%s:%s" with the "%s_1" name of the Impacts group).
/// </summary>
public sealed record ImpactAudio(string ExplodeSound, string ScrapeSound, IReadOnlyList<ImpactTier> Tiers);

/// <summary>
/// Wind noise (audWind, pack tag 0x7A2440 at vehAudio +0x20; registration FUN_005713D0, runtime vtable 0x635170):
/// BankName +0x04, Sample +0x24, MinSpeed +0x44, MaxSpeed +0x48, MaxSpeedVolume +0x4C (m/s; audio.md "Wind").
/// </summary>
public sealed record WindAudio(string BankName, string Sample, float MinSpeed, float MaxSpeed, float MaxSpeedVolume);

/// <summary>
/// Exhaust pop / backfire (audBackfire, pack tag 0x7A2498 at vehAudio +0x54[3], chosen by FUN_002D2448 as
/// [min(carcfg +0x53, 2)], or [0] for single-level records; audio.md "Backfire"). Strings are 32 bytes, the rest f32.
/// </summary>
public sealed record BackfireAudio(string BankName, string UpshiftSoundName, float UpshiftVolumeBase, float UpshiftVolumeRatio,
    string DownshiftSoundName, string BackfireSoundName, float BackfireThrottle, float BackfireTriggerRpm, float BackfireCutoffRpm);

/// <summary>
/// Gear-change sounds (audGearshift, pack tag 0x7A1E98 at vehAudio +0x48[3], chosen by FUN_002D2478 as
/// [min(carcfg +0x5A, 2)]): BankName +0x04, then ten 0x28-byte shifts from +0x24 (Sample 32 bytes, Volume +0x20,
/// Delay +0x24): upshifts into game gears 3..7, then downshifts into gears 6..2 (audio.md "Gear shifts").
/// </summary>
public sealed record GearshiftAudio(string BankName, IReadOnlyList<GearshiftSound> Shifts);

public sealed record GearshiftSound(string Sample, float Volume, float Delay);

/// <summary>
/// Horn (audHorn, pack tag 0x7B08B8 at vehAudio +0x1C; runtime +0x64, class FUN_0056F7E8): BankName +0x04,
/// Sample +0x24, Volume +0x44 (audio.md "Horn").
/// </summary>
public sealed record HornAudio(string BankName, string Sample, float Volume);

/// <summary>
/// Siren (pack tag 0x79ED70 at vehAudio +0x24; runtime +0x78, class FUN_00209A80): Volume +0x04, ReverbClosest +0x10,
/// ReverbFurthest +0x14, NearDist +0x18, FarDist +0x1C (+0x08 / +0x0C unread). The sample comes from the city table at
/// 0x615740 (`Sirens_Helicopt:SIREN` in all four); audio.md "Siren".
/// </summary>
public sealed record SirenAudio(float Volume, float ReverbClosest, float ReverbFurthest, float NearDist, float FarDist);

/// <summary>
/// Suspension sounds (vehAudio +0x3C / +0x40 / +0x44, chosen by FUN_002D24A8: 0 for single-level records, else
/// carcfg +0x60 `HydraulicsState1` → 2, +0x5F `HydraulicsState0` → 1, else 0; fields FUN_00307D98 after the base
/// FUN_0056FBD8): BankName +0x04, AirRiseSound +0x24, AirDropSound +0x44, HydraulicRiseSound +0x64,
/// HydraulicDropSound +0x84 (32-byte strings). Played per wheel by FUN_00307A20 (air, car +0x188) / FUN_00307B90
/// (hydraulics, car +0x18C); audio.md "Suspension".
/// </summary>
public sealed record SuspensionAudio(uint Tag, string BankName, string AirRiseSound, string AirDropSound, string HydraulicRiseSound, string HydraulicDropSound);

public sealed record VehicleAudio(bool SingleLevel, AudioCurve? RevCurve, IReadOnlyList<VehicleAudioLevel> Levels, IReadOnlyList<WheelAudio> Wheels, ImpactAudio? Impact, WindAudio? Wind = null, IReadOnlyList<BackfireAudio>? Backfires = null, IReadOnlyList<GearshiftAudio>? Gearshifts = null,
    IReadOnlyList<EngineAudio>? Turbos = null, int Kind = 0, HornAudio? Horn = null, SirenAudio? Siren = null,
    IReadOnlyList<SuspensionAudio?>? Suspension = null)
{
    public const uint Tag = 0x007A1A28, EngineAudioTag = 0x007A1DF0, ParamsTag = 0x007A1A80, CurveTag = 0x0079E730, WheelTag = 0x007B0940, ImpactTag = 0x007ADED0, WindTag = 0x007A2440, BackfireTag = 0x007A2498, GearshiftTag = 0x007A1E98, HornTag = 0x007B08B8, SirenTag = 0x0079ED70;

    /// <summary>
    /// Reads the record. Packs built with the newer packing tool (most cars) use the tags above; the d_ variants
    /// use the base set, 0x488 lower (see <see cref="Models.CityTags"/>).
    /// </summary>
    public static VehicleAudio? Read(byte[] data) => TagDeltas.Select(d => Read(data, d)).FirstOrDefault(v => v is not null);

    /// <summary>
    /// Tag offsets of the packer builds seen in vp_x.dat main packs, relative to the tags above: most cars 0, the
    /// base set −0x488, the vp_d_x packs +0x1308, the SL500 / SL55 AMG packs +0x200.
    /// </summary>
    public static readonly uint[] TagDeltas = [0, unchecked((uint)-0x488), 0x1308, 0x200];

    private static VehicleAudio? Read(byte[] data, uint delta)
    {
        if (data.Length < 0x100) return null;
        uint tag = Tag + delta, engineTag = EngineAudioTag + delta, paramsTag = ParamsTag + delta, curveTag = CurveTag + delta;
        uint baseAddr = U32(data, 0) - 0x80;
        int Ptr(int at)
        {
            uint p = U32(data, at);
            long off = (long)p - baseAddr;
            return p == 0 || off < 0 || off + 4 > data.Length ? -1 : (int)off;
        }
        bool Is(int off, uint tag) => off >= 0 && U32(data, off) == tag;

        for (int o = 0x80; o + 0xA8 <= data.Length; o += 4)
        {
            if (U32(data, o) != tag) continue;
            int e0 = Ptr(o + 0x6C), x0 = Ptr(o + 0x80), p0 = Ptr(o + 0x94);
            if (!Is(e0, engineTag) || !Is(x0, engineTag) || !Is(p0, paramsTag)) continue;
            var levels = new List<VehicleAudioLevel>();
            for (int l = 0; l < 5; l++)
            {
                int e = Ptr(o + 0x6C + l * 4), x = Ptr(o + 0x80 + l * 4), p = Ptr(o + 0x94 + l * 4);
                if (!Is(e, engineTag) || !Is(x, engineTag) || !Is(p, paramsTag)) break;
                levels.Add(new VehicleAudioLevel(ReadEngine(data, e, Ptr, curveTag), ReadEngine(data, x, Ptr, curveTag), ReadParams(data, p)));
            }
            var wheels = new List<WheelAudio>();
            for (int l = 0; l < 3; l++)
            {
                int w = Ptr(o + 0x30 + l * 4);
                if (!Is(w, WheelTag + delta)) break;
                wheels.Add(ReadWheel(data, w));
            }
            ImpactAudio? impact = null;
            int im = Ptr(o + 0x18);
            if (Is(im, ImpactTag + delta))
            {
                int tiers = Ptr(im + 0x44);
                var list = new List<ImpactTier>();
                for (int t = 0; t < 3 && tiers >= 0; t++)
                {
                    int r = tiers + t * 0x34;
                    list.Add(new ImpactTier(Str(data, r + 0x14, 32), F(data, r), F(data, r + 4), F(data, r + 8), F(data, r + 0xC), F(data, r + 0x10)));
                }
                impact = new ImpactAudio(Str(data, im + 4, 32), Str(data, im + 0x24, 32), list);
            }
            WindAudio? wind = null;
            int wd = Ptr(o + 0x20);
            if (Is(wd, WindTag + delta))
                wind = new WindAudio(Str(data, wd + 4, 32), Str(data, wd + 0x24, 32), F(data, wd + 0x44), F(data, wd + 0x48), F(data, wd + 0x4C));
            var backfires = new List<BackfireAudio>();
            for (int l = 0; l < 3; l++)
            {
                int b = Ptr(o + 0x54 + l * 4);
                if (!Is(b, BackfireTag + delta)) break;
                backfires.Add(new BackfireAudio(Str(data, b + 4, 32), Str(data, b + 0x24, 32), F(data, b + 0x44), F(data, b + 0x48),
                    Str(data, b + 0x4C, 32), Str(data, b + 0x6C, 32), F(data, b + 0x8C), F(data, b + 0x90), F(data, b + 0x94)));
            }
            var gearshifts = new List<GearshiftAudio>();
            for (int l = 0; l < 3; l++)
            {
                int g = Ptr(o + 0x48 + l * 4);
                if (!Is(g, GearshiftTag + delta) || g + 0x24 + 10 * 0x28 > data.Length) break;
                var shifts = new List<GearshiftSound>();
                for (int i = 0; i < 10; i++)
                {
                    int r = g + 0x24 + i * 0x28;
                    shifts.Add(new GearshiftSound(Str(data, r, 32), F(data, r + 0x20), F(data, r + 0x24)));
                }
                gearshifts.Add(new GearshiftAudio(Str(data, g + 4, 32), shifts));
            }
            HornAudio? horn = null;
            int hn = Ptr(o + 0x1C);
            if (Is(hn, HornTag + delta))
                horn = new HornAudio(Str(data, hn + 4, 32), Str(data, hn + 0x24, 32), F(data, hn + 0x44));
            SirenAudio? siren = null;
            int sn = Ptr(o + 0x24);
            if (Is(sn, SirenTag + delta))
                siren = new SirenAudio(F(data, sn + 4), F(data, sn + 0x10), F(data, sn + 0x14), F(data, sn + 0x18), F(data, sn + 0x1C));
            // Turbo engine-audio objects (+0x60[3], FUN_002D23E8: [min(carcfg +0x55, 2)]).
            var turbos = new List<EngineAudio>();
            for (int l = 0; l < 3; l++)
            {
                int t = Ptr(o + 0x60 + l * 4);
                if (!Is(t, engineTag)) break;
                turbos.Add(ReadEngine(data, t, Ptr, curveTag));
            }
            var suspension = new List<SuspensionAudio?>();
            for (int l = 0; l < 3; l++)
            {
                int s = Ptr(o + 0x3C + l * 4);
                suspension.Add(s < 0 || s + 0xA4 > data.Length ? null
                    : new SuspensionAudio(U32(data, s), Str(data, s + 4, 32), Str(data, s + 0x24, 32), Str(data, s + 0x44, 32), Str(data, s + 0x64, 32), Str(data, s + 0x84, 32)));
            }
            return new VehicleAudio(data[o + 0x0C] != 0, ReadCurve(data, Ptr(o + 0x2C), Ptr, curveTag), levels, wheels, impact, wind, backfires, gearshifts,
                turbos, I32(data, o + 0x10), horn, siren, suspension);
        }
        return null;
    }

    private static EngineAudio ReadEngine(byte[] d, int o, Func<int, int> ptr, uint curveTag)
    {
        int count = Math.Clamp(I32(d, o + 0x34), 0, 8);
        int table = ptr(o + 0x38);
        var samples = new List<EngineSample>();
        for (int i = 0; i < count && table >= 0; i++)
        {
            int s = table + i * 0x2C;
            samples.Add(new EngineSample(Str(d, s, 32), F(d, s + 0x20), F(d, s + 0x24), F(d, s + 0x28)));
        }
        AudioCurve? C(int at) => ReadCurve(d, ptr(o + at), ptr, curveTag);
        return new EngineAudio(Str(d, o + 4, 32), F(d, o + 0x24), F(d, o + 0x28), F(d, o + 0x2C), F(d, o + 0x30), samples,
            F(d, o + 0x3C), F(d, o + 0x40), F(d, o + 0x44), F(d, o + 0x48), F(d, o + 0x4C), F(d, o + 0x50), F(d, o + 0x54),
            F(d, o + 0x58), F(d, o + 0x5C), F(d, o + 0x60), I32(d, o + 0x64), Str(d, o + 0x68, 32),
            C(0x88), C(0x8C), C(0x90), C(0x94), C(0x98));
    }

    private static WheelAudio ReadWheel(byte[] d, int o) => new(
        Str(d, o + 0x24, 32), Str(d, o + 0x44, 32), Str(d, o + 0x64, 32), Str(d, o + 0x84, 32),
        F(d, o + 0xA4), F(d, o + 0xA8), F(d, o + 0xAC), [F(d, o + 0xB0), F(d, o + 0xB4), F(d, o + 0xB8), F(d, o + 0xBC)],
        F(d, o + 0xC0), F(d, o + 0xC4), F(d, o + 0xC8), F(d, o + 0xCC), F(d, o + 0xD0),
        Str(d, o + 0xD4, 32), Str(d, o + 0xF4, 32), F(d, o + 0x114), F(d, o + 0x118),
        F(d, o + 0x11C), F(d, o + 0x120), F(d, o + 0x124), F(d, o + 0x128), F(d, o + 0x12C), F(d, o + 0x130));

    private static VehicleAudioParams ReadParams(byte[] d, int o) => new(
        F(d, o + 0x04), F(d, o + 0x08), F(d, o + 0x0C), F(d, o + 0x10), F(d, o + 0x14), F(d, o + 0x18), F(d, o + 0x1C),
        F(d, o + 0x20), F(d, o + 0x24), F(d, o + 0x28), F(d, o + 0x2C), F(d, o + 0x30), F(d, o + 0x34), F(d, o + 0x38),
        F(d, o + 0x3C), F(d, o + 0x40), F(d, o + 0x44), F(d, o + 0x48), F(d, o + 0x4C), F(d, o + 0x50),
        I32(d, o + 0x54), I32(d, o + 0x58), I32(d, o + 0x5C));

    private static AudioCurve? ReadCurve(byte[] d, int o, Func<int, int> ptr, uint curveTag)
    {
        if (o < 0 || o + 0x1C > d.Length || U32(d, o) != curveTag) return null;
        int n = Math.Clamp(I32(d, o + 0x14), 0, 64);
        int seg = ptr(o + 0x18);
        var segments = new List<CurveSegment>();
        for (int i = 0; i < n && seg >= 0 && seg + (i + 1) * 0x24 <= d.Length; i++)
        {
            int s = seg + i * 0x24;
            segments.Add(new CurveSegment(F(d, s + 0x10), F(d, s + 0x18), F(d, s + 0x1C), F(d, s + 0x20)));
        }
        return new AudioCurve(F(d, o + 4), F(d, o + 8), F(d, o + 0x0C), F(d, o + 0x10), segments);
    }

    private static uint U32(byte[] d, int o) => BinaryPrimitives.ReadUInt32LittleEndian(d.AsSpan(o));
    private static int I32(byte[] d, int o) => BinaryPrimitives.ReadInt32LittleEndian(d.AsSpan(o));
    private static float F(byte[] d, int o) => BinaryPrimitives.ReadSingleLittleEndian(d.AsSpan(o));
    private static string Str(byte[] d, int o, int max)
    {
        int end = Array.IndexOf(d, (byte)0, o, max);
        return Encoding.ASCII.GetString(d, o, (end < 0 ? o + max : end) - o);
    }
}
