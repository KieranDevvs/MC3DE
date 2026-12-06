using System.Globalization;
using System.Text;

namespace MC3DE.Formats.Vehicles;

/// <summary>
/// A car's customisation config (tune/vehicle/customdata/{car}[_n].carcfg): a text "CarCfg { Key value }" block.
/// The unsuffixed file is the stock setup; _1.._20 and _dub are preset variants. Index 0 = front axle, 1 = rear.
/// <code>
/// RimSize0/1     rim size 12-28 (`rim_12`..`rim_28`): diameter (RimSize + 3) · 0.0254 m (DAT_00669A10)
/// TireWidth0/1   width index 0-8           (0.195 + 0.02n m: DAT_00619A18 via FUN_004AFAB0; names tw_195..tw_355)
/// TireProfile0/1 sidewall index 0-7        slot within the tyre model; tire.ppf inner/outer 0.42 .. 0.83
/// TireMdlIdx     tyre model 0-10           tire.ppf slot = TireMdlIdx * 8 + TireProfile
/// RimMdlIdx      rim model                 index among the non-empty slots of rim.ppf
/// </code>
/// </summary>
public sealed class CarConfig
{
    private readonly Dictionary<string, string> _values;

    private CarConfig(Dictionary<string, string> values) => _values = values;

    public static CarConfig Read(byte[] data)
    {
        var values = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var raw in Encoding.ASCII.GetString(data).Split('\n'))
        {
            var line = raw.Trim();
            int space = line.IndexOfAny([' ', '\t']);
            if (space <= 0 || line.EndsWith('{')) continue;
            values[line[..space]] = line[(space + 1)..].Trim();
        }
        return new CarConfig(values);
    }

    public string? this[string key] => _values.GetValueOrDefault(key);

    public float Float(string key, float fallback = 0) =>
        float.TryParse(this[key], NumberStyles.Float, CultureInfo.InvariantCulture, out var f) ? f : fallback;

    public int Int(string key, int fallback = 0) => int.TryParse(this[key], out var i) ? i : fallback;

    /// <summary>
    /// Rim diameters in metres by RimSize 12..28 (DAT_00669A10, indexed RimSize − 12 by FUN_004AF978, beside the UI
    /// names `rim_12`..`rim_28`): 0.381 .. 0.7874, i.e. (RimSize + 3) inches.
    /// </summary>
    public static float RimDiameter(int rimSize) => (Math.Clamp(rimSize, 12, 28) + 3) * 0.0254f;

    /// <summary>Rim radius in metres for an axle (0 = front, 1 = rear).</summary>
    public float RimRadius(int axle) => RimDiameter(Int($"RimSize{axle}", 18)) / 2;

    /// <summary>Tyre widths in metres by TireWidth index (DAT_00619A18, read by FUN_004AFAB0; the names at 0x669BD8
    /// are tw_195 .. tw_355).</summary>
    public static readonly float[] Widths = [0.195f, 0.215f, 0.235f, 0.255f, 0.275f, 0.295f, 0.315f, 0.335f, 0.355f];

    /// <summary>Rim-to-tyre diameter ratio by TireProfile (DAT_00669840).</summary>
    public static readonly float[] ProfileRatios = [0.4155f, 0.4758f, 0.5389f, 0.6f, 0.66f, 0.725f, 0.782f, 0.83f];

    /// <summary>Tyre width in metres for an axle (vehicle +0x12D4 / +0x12CC, set at 0x2C6770).</summary>
    public float TyreWidth(int axle) => Widths[Math.Clamp(Int($"TireWidth{axle}"), 0, Widths.Length - 1)];

    /// <summary>
    /// Tyre outer diameter in metres for an axle (FUN_004AF978): the rim diameter (DAT_00669A10[RimSize − 12],
    /// <see cref="RimDiameter"/>) divided by the profile's ratio (DAT_00669840[TireProfile]). The car draw scales the
    /// tyre model by (2 · width, diameter, diameter) (0x2F864C).
    /// </summary>
    public float TyreDiameter(int axle) =>
        RimDiameter(Int($"RimSize{axle}", 18)) / ProfileRatios[Math.Clamp(Int($"TireProfile{axle}"), 0, ProfileRatios.Length - 1)];

    /// <summary>tire.ppf slot for an axle.</summary>
    public int TyreSlot(int axle) => Int("TireMdlIdx") * 8 + Int($"TireProfile{axle}");

    /// <summary>tire.ppf slot of a two-wheeler's tyre: the catalog's `biketires` list (whl_tire_streetbike_a..e,
    /// whl_tire_chopper_a..e) follows the 11 car tyre models × 8 profiles, so slot 88 + BikeTireMdlIdx.</summary>
    public int BikeTyreSlot => 88 + Int("BikeTireMdlIdx");

    public int RimModel => Int("RimMdlIdx");
}
