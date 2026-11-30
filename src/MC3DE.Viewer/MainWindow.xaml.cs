using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using MC3DE.Formats.Archives;
using MC3DE.Formats.Imaging;
using MC3DE.Formats.Textures;
using Microsoft.Win32;

namespace MC3DE.Viewer;

public partial class MainWindow : Window
{
    private IGameArchive? _archive;
    private IGameArchive? _textureArchive;
    private List<ArchiveEntry> _textures = [];
    private Texture? _current;
    private ArchiveEntry? _currentEntry;

    public MainWindow()
    {
        InitializeComponent();
        ZoomLabel.Text = "2x";
        Closed += (_, _) => { _archive?.Dispose(); _textureArchive?.Dispose(); };
        Loaded += (_, _) =>
        {
            var found = FindDefaultArchive();
            if (found is not null) LoadArchive(found);
            else Status.Text = "Open ASSETS.DAT from your extracted disc to begin.";
        };
    }

    /// <summary>Looks for game/ASSETS.DAT next to the repo, walking up from the executable.</summary>
    private static string? FindDefaultArchive()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
        {
            var candidate = Path.Combine(dir.FullName, "game", "ASSETS.DAT");
            if (File.Exists(candidate)) return candidate;
        }
        return null;
    }

    private void LoadArchive(string path)
    {
        try
        {
            _archive?.Dispose();
            _archive = GameArchive.Open(path);
            _textures = _archive.Entries
                .Where(e => e.Name.EndsWith(".tex", StringComparison.OrdinalIgnoreCase))
                .DistinctBy(e => e.Name, StringComparer.OrdinalIgnoreCase)
                .ToList();
            ArchiveLabel.Text = path;
            ApplyFilter();
            var loader = new MC3DE.Formats.Models.ModelLoader(_archive);
            // Streamed city textures live in TEXTURE.DAT next to ASSETS.DAT.
            string texDat = Path.Combine(Path.GetDirectoryName(path)!, "TEXTURE.DAT");
            if (File.Exists(texDat))
            {
                _textureArchive?.Dispose();
                _textureArchive = GameArchive.Open(texDat);
                loader.TextureArchive = _textureArchive;
            }
            Models.SetLoader(loader);

            // --model <path> opens the Models tab on that model.
            var args = Environment.GetCommandLineArgs();
            int i = Array.IndexOf(args, "--model");
            if (i > 0 && i + 1 < args.Length)
            {
                Tabs.SelectedItem = ModelsTab;
                Models.Select(args[i + 1]);
                // --view <zoom> [yaw pitch]: scripted camera, e.g. --view 0.2 2.4 0.3
                int v = Array.IndexOf(args, "--view");
                double Arg(int k) => double.Parse(args[k], System.Globalization.CultureInfo.InvariantCulture);
                if (v > 0 && v + 1 < args.Length)
                    Models.SetView(Arg(v + 1), v + 3 < args.Length ? Arg(v + 2) : null, v + 3 < args.Length ? Arg(v + 3) : null);
            }
        }
        catch (Exception ex) when (ex is IOException or InvalidDataException)
        {
            MessageBox.Show(this, ex.Message, "Could not open archive", MessageBoxButton.OK, MessageBoxImage.Error);
        }
    }

    private void ApplyFilter()
    {
        var text = Filter.Text.Trim();
        bool hideProxies = HideProxies.IsChecked == true;
        var items = _textures
            .Where(e => text.Length == 0 || e.Name.Contains(text, StringComparison.OrdinalIgnoreCase))
            .Where(e => !hideProxies || !e.Name.EndsWith("_proxy.tex", StringComparison.OrdinalIgnoreCase))
            .ToList();
        TextureList.ItemsSource = items;
        TextureList.DisplayMemberPath = nameof(ArchiveEntry.Name);
        if (items.Count > 0) TextureList.SelectedIndex = 0;
        Status.Text = $"{items.Count:N0} of {_textures.Count:N0} textures";
    }

    private void ShowTexture(ArchiveEntry entry)
    {
        try
        {
            _current = Texture.Read(_archive!.Read(entry));
            _currentEntry = entry;
        }
        catch (Exception ex) when (ex is InvalidDataException or NotSupportedException)
        {
            _current = null;
            Preview.Source = null;
            Info.Text = $"{entry.Name}: {ex.Message}";
            return;
        }

        MipBox.SelectionChanged -= MipBox_SelectionChanged;
        MipBox.ItemsSource = Enumerable.Range(0, _current.Mips.Count)
            .Select(i => { var (w, h) = _current.MipSize(i); return $"{i}  ({w}x{h})"; })
            .ToList();
        MipBox.SelectedIndex = 0;
        MipBox.SelectionChanged += MipBox_SelectionChanged;

        Info.Text = $"{_current.Width}x{_current.Height}  {_current.Format}  mips {_current.Mips.Count}  " +
                    $"flags 0x{_current.Flags:X4} 0x{_current.Flags2:X8}  ({entry.Size:N0} bytes)";
        Redraw();
    }

    private void Redraw()
    {
        if (_current is null) return;
        int level = Math.Max(0, MipBox.SelectedIndex);
        var (w, h) = _current.MipSize(level);
        var rgba = _current.ToRgba(level);

        // WPF wants BGRA; optionally force opaque to inspect colour under transparent areas.
        bool opaque = IgnoreAlpha.IsChecked == true;
        for (int i = 0; i < rgba.Length; i += 4)
        {
            (rgba[i], rgba[i + 2]) = (rgba[i + 2], rgba[i]);
            if (opaque) rgba[i + 3] = 255;
        }
        var bmp = BitmapSource.Create(w, h, 96, 96, PixelFormats.Bgra32, null, rgba, w * 4);
        bmp.Freeze();
        Preview.Source = bmp;
    }

    private void OpenArchive_Click(object sender, RoutedEventArgs e)
    {
        var dlg = new OpenFileDialog { Filter = "Game archives (*.DAT)|*.DAT|All files|*.*", Title = "Open ASSETS.DAT" };
        if (dlg.ShowDialog(this) == true) LoadArchive(dlg.FileName);
    }

    private void Filter_TextChanged(object sender, RoutedEventArgs e) => ApplyFilter();

    private void TextureList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (TextureList.SelectedItem is ArchiveEntry entry) ShowTexture(entry);
    }

    private void MipBox_SelectionChanged(object sender, SelectionChangedEventArgs e) => Redraw();

    private void Redraw_Click(object sender, RoutedEventArgs e) => Redraw();

    private void Zoom_ValueChanged(object sender, RoutedPropertyChangedEventArgs<double> e)
    {
        if (PreviewScale is null) return;
        PreviewScale.ScaleX = PreviewScale.ScaleY = e.NewValue;
        ZoomLabel.Text = $"{e.NewValue:0.##}x";
    }

    private void Export_Click(object sender, RoutedEventArgs e)
    {
        if (_current is null || _currentEntry is null) return;
        int level = Math.Max(0, MipBox.SelectedIndex);
        var dlg = new SaveFileDialog
        {
            Filter = "PNG image (*.png)|*.png",
            FileName = Path.GetFileNameWithoutExtension(_currentEntry.Name) + (level > 0 ? $".mip{level}" : "") + ".png",
        };
        if (dlg.ShowDialog(this) != true) return;
        var (w, h) = _current.MipSize(level);
        PngWriter.Write(dlg.FileName, w, h, _current.ToRgba(level));
        Status.Text = $"Exported {dlg.FileName}";
    }
}
