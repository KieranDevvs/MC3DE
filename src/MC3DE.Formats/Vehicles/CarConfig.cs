using System.Globalization;
using System.Text;

namespace MC3DE.Formats.Vehicles;

/// <summary>
/// A car's customisation config (tune/vehicle/customdata/{car}[_n].carcfg): a text "CarCfg { Key value }" block.
/// The unsuffixed file is the stock setup; _1.._20 and _dub are preset variants. Index 0 = front axle, 1 = rear.
/// <code>
/// RimSize0/1     rim diameter in inches (12-28)
/// TireWidth0/1   width index 0-8           (inferred: (205 + 20n) mm; 350Z 1/2 = 225/245 like the real car)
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

    /// <summary>Rim radius in metres for an axle (0 = front, 1 = rear).</summary>
    public float RimRadius(int axle) => Int($"RimSize{axle}") * 0.0254f / 2;

    /// <summary>Tyre width in metres for an axle (inferred mapping, see the class remarks).</summary>
    public float TyreWidth(int axle) => (205 + 20 * Int($"TireWidth{axle}")) / 1000f;

    /// <summary>tire.ppf slot for an axle.</summary>
    public int TyreSlot(int axle) => Int("TireMdlIdx") * 8 + Int($"TireProfile{axle}");

    public int RimModel => Int("RimMdlIdx");
}
