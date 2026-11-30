using System.IO;
using System.Numerics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Media.Media3D;
using MC3DE.Formats.Models;

namespace MC3DE.Viewer;

public partial class ModelView : UserControl
{
    private ModelLoader? _loader;
    private List<string> _paths = [];
    private readonly Dictionary<string, ImageBrush?> _brushCache = new(StringComparer.OrdinalIgnoreCase);

    // Orbit camera state
    private double _yaw = 0.8, _pitch = 0.35, _distance = 8;
    private Point3D _target;
    private Point? _dragStart;

    public ModelView() => InitializeComponent();

    /// <summary>Selects a model by path (used for scripted checks and command-line selection).</summary>
    public void Select(string path)
    {
        var match = _paths.FirstOrDefault(p => p.Equals(path, StringComparison.OrdinalIgnoreCase));
        if (match is null) { Info.Text = $"Model not found: {path}"; return; }
        Filter.Text = match; // narrows the list (substring match, so similar names may remain)
        ApplyFilter();
        ModelList.SelectedIndex = ((IList<string>)ModelList.ItemsSource).IndexOf(match);
        ModelList.ScrollIntoView(match);
    }

    public void SetLoader(ModelLoader loader)
    {
        _loader = loader;
        _brushCache.Clear();
        // Text models first, then every compiled part of every car package ("vp_x.dat:part.mesh.pck").
        _paths = loader.ModelPaths
            .Concat(loader.PackagePaths.Select(p => $"{p}:car"))               // whole stock cars
            .Concat(loader.CityPaths)                                          // whole city files
            .Concat(loader.PackagePaths.SelectMany(loader.PartPaths))         // individual parts
            .Concat(new[] { "resources/vehicle/tire.ppf", "resources/vehicle/rim.ppf" }.Where(loader.Exists).SelectMany(loader.SlotMeshPaths)) // streamed meshes
            .ToList();
        ApplyFilter();
    }

    private void ApplyFilter()
    {
        var text = Filter.Text.Trim();
        ModelList.ItemsSource = _paths.Where(p => text.Length == 0 || p.Contains(text, StringComparison.OrdinalIgnoreCase)).ToList();
    }

    private void Show()
    {
        if (_loader is null || ModelList.SelectedItem is not string path) return;
        string lod = (LodBox.SelectedItem as ComboBoxItem)?.Content as string ?? "high";
        var model = _loader.Load(path, lod);

        var group = new Model3DGroup();
        var min = new Vector3(float.MaxValue);
        var max = new Vector3(float.MinValue);
        int tris = 0;
        foreach (var part in model.Parts)
        {
            for (int m = 0; m < part.Mesh.Materials.Count; m++)
            {
                var mat = part.Mesh.Materials[m];
                var geo = new MeshGeometry3D();
                // Each material gets its own copy of the vertices it uses.
                var remap = new Dictionary<int, int>();
                foreach (int vi in mat.Triangles)
                {
                    if (!remap.TryGetValue(vi, out int ni))
                    {
                        var v = part.Mesh.Vertices[vi];
                        var p = Vector3.Transform(v.Position, part.Transform);
                        min = Vector3.Min(min, p); max = Vector3.Max(max, p);
                        ni = geo.Positions.Count;
                        geo.Positions.Add(new Point3D(p.X, p.Y, p.Z));
                        geo.TextureCoordinates.Add(new Point(v.Uv.X, v.Uv.Y));
                        remap[vi] = ni;
                    }
                    geo.TriangleIndices.Add(ni);
                }
                tris += mat.Triangles.Length / 3;
                geo.Freeze();

                Material material = Wireframe.IsChecked == true
                    ? new DiffuseMaterial(new SolidColorBrush(Color.FromRgb(180, 180, 190)))
                    : new DiffuseMaterial((Brush?)BrushFor(part.MaterialTextures[m]) ?? new SolidColorBrush(Color.FromRgb(160, 160, 170)));
                // Double-sided: strip winding (TRISTRIP2) is inferred, so never hide back faces.
                group.Children.Add(new GeometryModel3D(geo, material) { BackMaterial = material });
            }
        }
        ModelRoot.Content = group;

        if (min.X <= max.X)
        {
            var centre = (min + max) / 2;
            _target = new Point3D(centre.X, centre.Y, centre.Z);
            _distance = Math.Max(1, (max - min).Length() * 1.4);
        }
        UpdateCamera();
        Info.Text = $"{path}  [{model.Lod}]  parts {model.Parts.Count}  triangles {tris:N0}" +
                    (model.Warnings.Count > 0 ? $"  warnings: {string.Join("; ", model.Warnings)}" : "") +
                    "   (drag to orbit, wheel to zoom)";
    }

    private ImageBrush? BrushFor(string? texturePath)
    {
        if (texturePath is null || _loader is null) return null;
        if (_brushCache.TryGetValue(texturePath, out var cached)) return cached;
        ImageBrush? brush = null;
        try
        {
            var tex = _loader.LoadTexture(texturePath);
            if (tex is not null)
            {
                var rgba = tex.ToRgba();
                for (int i = 0; i < rgba.Length; i += 4) (rgba[i], rgba[i + 2]) = (rgba[i + 2], rgba[i]);
                var bmp = BitmapSource.Create(tex.Width, tex.Height, 96, 96, PixelFormats.Bgra32, null, rgba, tex.Width * 4);
                bmp.Freeze();
                brush = new ImageBrush(bmp) { ViewportUnits = BrushMappingMode.Absolute, TileMode = TileMode.Tile };
                brush.Freeze();
            }
        }
        catch (Exception ex) when (ex is InvalidDataException or NotSupportedException) { }
        _brushCache[texturePath] = brush;
        return brush;
    }

    private void UpdateCamera()
    {
        var dir = new Vector3D(Math.Cos(_pitch) * Math.Sin(_yaw), Math.Sin(_pitch), Math.Cos(_pitch) * Math.Cos(_yaw));
        Camera.Position = _target + dir * _distance;
        Camera.LookDirection = -dir * _distance;
        Camera.UpDirection = new Vector3D(0, 1, 0);
    }

    private void View_MouseDown(object sender, MouseButtonEventArgs e) { _dragStart = e.GetPosition(this); ((UIElement)sender).CaptureMouse(); }
    private void View_MouseUp(object sender, MouseButtonEventArgs e) { _dragStart = null; ((UIElement)sender).ReleaseMouseCapture(); }

    private void View_MouseMove(object sender, MouseEventArgs e)
    {
        if (_dragStart is not { } start) return;
        var p = e.GetPosition(this);
        _yaw -= (p.X - start.X) * 0.01;
        _pitch = Math.Clamp(_pitch + (p.Y - start.Y) * 0.01, -1.5, 1.5);
        _dragStart = p;
        UpdateCamera();
    }

    /// <summary>Scales the camera distance (e.g. 0.25 = 4x closer) and optionally sets yaw/pitch; for scripted captures.</summary>
    public void SetView(double zoom, double? yaw = null, double? pitch = null)
    {
        _distance *= zoom;
        if (yaw is { } y) _yaw = y;
        if (pitch is { } p) _pitch = p;
        UpdateCamera();
    }

    private void View_MouseWheel(object sender, MouseWheelEventArgs e)
    {
        _distance *= e.Delta > 0 ? 0.88 : 1.14;
        UpdateCamera();
    }

    private void Filter_TextChanged(object sender, TextChangedEventArgs e) => ApplyFilter();
    private void ModelList_SelectionChanged(object sender, SelectionChangedEventArgs e) => Show();
    private void Lod_SelectionChanged(object sender, SelectionChangedEventArgs e) => Show();
    private void Redraw_Click(object sender, RoutedEventArgs e) => Show();
}
