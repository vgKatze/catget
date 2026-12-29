using Catget.Settings.Models;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Storage.Streams;
using Windows.UI;

namespace Catget.Settings.Controls;

public sealed partial class LiveWidgetPreviewCard : UserControl
{
    public event Action<string>? WidgetClicked;

    private string? _lastArtUrl;
    private BitmapImage? _cachedArt;

    public LiveWidgetPreviewCard()
    {
        InitializeComponent();
    }

    public void UpdatePreview(SettingsStatePayload state, string previewTitle)
    {
        SectionTitle.Text = previewTitle;

        var isDark = string.Equals(state.ResolvedTheme, "dark", StringComparison.OrdinalIgnoreCase);
        var opacity = Math.Clamp(state.Config.General.Opacity, 0.0, 1.0);

        TaskbarSurface.Background = new SolidColorBrush(isDark
            ? Color.FromArgb(220, 28, 28, 30)
            : Color.FromArgb(230, 238, 238, 242));
        TaskbarSurface.BorderBrush = new SolidColorBrush(isDark
            ? Color.FromArgb(30, 255, 255, 255)
            : Color.FromArgb(26, 0, 0, 0));

        LeftZone.Children.Clear();
        RightZone.Children.Clear();

        var weatherOnLeft = state.Config.Weather.Slot is "auto_left" or "left";
        var musicOnLeft = state.Config.Music.Slot is "auto_left" or "left";

        var sameSide = weatherOnLeft == musicOnLeft;
        var coupled = sameSide && state.Config.Weather.Enabled && state.Config.Music.Enabled;
        var weatherFirst = !coupled || state.Preview.WeatherFirstWhenAdjacent;

        if (state.Config.Weather.Enabled)
        {
            var pill = BuildWeatherPill(state, isDark, opacity, coupled, weatherFirst);
            if (weatherOnLeft) LeftZone.Children.Add(pill);
            else RightZone.Children.Add(pill);
        }

        if (state.Config.Music.Enabled)
        {
            var pill = BuildMusicPill(state, isDark, opacity, coupled, weatherFirst);
            if (musicOnLeft)
            {
                if (coupled && !weatherFirst && LeftZone.Children.Count > 0) LeftZone.Children.Insert(0, pill);
                else LeftZone.Children.Add(pill);
            }
            else
            {
                if (coupled && !weatherFirst && RightZone.Children.Count > 0) RightZone.Children.Insert(0, pill);
                else RightZone.Children.Add(pill);
            }
        }
    }

    private Border BuildWeatherPill(SettingsStatePayload state, bool isDark, double opacity, bool coupled, bool weatherFirst)
    {
        var cfg = state.Config.Weather;
        var radius = coupled
            ? (weatherFirst ? new CornerRadius(6, 3, 3, 6) : new CornerRadius(3, 6, 6, 3))
            : new CornerRadius(6);

        var bgAlpha = cfg.ShowBackground
            ? (byte)Math.Round((isDark ? 20 : 165) * opacity)
            : (byte)0;
        var borderAlpha = cfg.ShowBorder
            ? (byte)(isDark ? 28 : 22)
            : (byte)0;

        var content = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            Spacing = 6,
            VerticalAlignment = VerticalAlignment.Center
        };

        content.Children.Add(new FontIcon
        {
            Glyph = WeatherGlyphFor(state.Preview.WeatherCondition),
            FontSize = 15,
            Foreground = new SolidColorBrush(isDark ? Color.FromArgb(255, 130, 195, 255) : Color.FromArgb(255, 0, 103, 192)),
            VerticalAlignment = VerticalAlignment.Center
        });

        content.Children.Add(new TextBlock
        {
            Text = string.IsNullOrEmpty(state.Preview.WeatherTemp) ? "--°" : state.Preview.WeatherTemp,
            FontSize = Math.Clamp(cfg.FontSize * 0.96, 10.5, 14.5),
            FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
            VerticalAlignment = VerticalAlignment.Center
        });

        if (cfg.MaxWidth >= 155 && !string.IsNullOrWhiteSpace(state.Preview.WeatherCity))
        {
            content.Children.Add(new TextBlock
            {
                Text = state.Preview.WeatherCity,
                FontSize = 11.5,
                Opacity = 0.72,
                VerticalAlignment = VerticalAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis,
                MaxWidth = 80
            });
        }

        var border = new Border
        {
            Height = 36,
            MaxWidth = Math.Clamp(cfg.MaxWidth * 0.95, 48, 220),
            Padding = new Thickness(Math.Clamp(cfg.Padding * 0.85, 6, 14), 0, Math.Clamp(cfg.Padding * 0.85, 6, 14), 0),
            CornerRadius = radius,
            Background = new SolidColorBrush(isDark
                ? Color.FromArgb(bgAlpha, 255, 255, 255)
                : Color.FromArgb(bgAlpha, 255, 255, 255)),
            BorderBrush = new SolidColorBrush(isDark
                ? Color.FromArgb(borderAlpha, 255, 255, 255)
                : Color.FromArgb(borderAlpha, 0, 0, 0)),
            BorderThickness = new Thickness(cfg.ShowBorder ? 1 : 0),
            Child = content
        };

        border.Tapped += (_, _) => WidgetClicked?.Invoke("weather");
        return border;
    }

    private Border BuildMusicPill(SettingsStatePayload state, bool isDark, double opacity, bool coupled, bool weatherFirst)
    {
        var cfg = state.Config.Music;
        var radius = coupled
            ? (weatherFirst ? new CornerRadius(3, 6, 6, 3) : new CornerRadius(6, 3, 3, 6))
            : new CornerRadius(6);

        var bgAlpha = cfg.ShowBackground
            ? (byte)Math.Round((isDark ? 20 : 165) * opacity)
            : (byte)0;
        var borderAlpha = cfg.ShowBorder
            ? (byte)(isDark ? 28 : 22)
            : (byte)0;

        var artSize = Math.Clamp(cfg.AlbumArtSize, 18, 28);
        var panel = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            Spacing = 8,
            VerticalAlignment = VerticalAlignment.Center
        };

        var artBorder = new Border
        {
            Width = artSize,
            Height = artSize,
            CornerRadius = new CornerRadius(4),
            Background = new SolidColorBrush(isDark ? Color.FromArgb(60, 0, 120, 212) : Color.FromArgb(40, 0, 120, 212)),
            VerticalAlignment = VerticalAlignment.Center
        };

        var img = TryDecodeArt(state.Preview.AlbumArtDataUrl);
        if (img is not null)
        {
            artBorder.Child = new Image { Source = img, Stretch = Stretch.UniformToFill };
        }
        else
        {
            artBorder.Child = new FontIcon
            {
                Glyph = "\uE8D6",
                FontSize = 12,
                Foreground = new SolidColorBrush(isDark ? Colors.White : Colors.Black)
            };
        }
        panel.Children.Add(artBorder);

        var compact = cfg.MaxWidth < 84;
        if (!compact)
        {
            var textStack = new StackPanel
            {
                VerticalAlignment = VerticalAlignment.Center,
                Spacing = 0,
                MaxWidth = Math.Clamp(cfg.MaxWidth * 0.72, 60, 210)
            };

            var useLyric = cfg.ShowLyricsOnTaskbar && state.Preview.SpotifyActive && !string.IsNullOrWhiteSpace(state.Preview.ActiveLyric);
            var primary = useLyric
                ? state.Preview.ActiveLyric!
                : state.Preview.SpotifyActive
                    ? (string.IsNullOrWhiteSpace(state.Preview.TrackTitle) ? "Spotify" : state.Preview.TrackTitle)
                    : "Spotify · Idle";

            var secondary = state.Preview.SpotifyActive
                ? (useLyric ? $"{state.Preview.TrackTitle} · {state.Preview.TrackArtist}" : state.Preview.TrackArtist)
                : string.Empty;

            textStack.Children.Add(new TextBlock
            {
                Text = primary,
                FontSize = Math.Clamp(cfg.FontSize * 0.92, 10, 13),
                FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
                TextTrimming = TextTrimming.CharacterEllipsis
            });

            if (!string.IsNullOrWhiteSpace(secondary))
            {
                textStack.Children.Add(new TextBlock
                {
                    Text = secondary,
                    FontSize = 10,
                    Opacity = 0.68,
                    TextTrimming = TextTrimming.CharacterEllipsis
                });
            }

            panel.Children.Add(textStack);
        }

        var border = new Border
        {
            Height = 36,
            MaxWidth = Math.Clamp(cfg.MaxWidth * 0.95, 44, 270),
            Padding = new Thickness(Math.Clamp(cfg.Padding * 0.75, 5, 12), 0, Math.Clamp(cfg.Padding * 0.85, 6, 12), 0),
            CornerRadius = radius,
            Background = new SolidColorBrush(isDark
                ? Color.FromArgb(bgAlpha, 255, 255, 255)
                : Color.FromArgb(bgAlpha, 255, 255, 255)),
            BorderBrush = new SolidColorBrush(isDark
                ? Color.FromArgb(borderAlpha, 255, 255, 255)
                : Color.FromArgb(borderAlpha, 0, 0, 0)),
            BorderThickness = new Thickness(cfg.ShowBorder ? 1 : 0),
            Child = panel
        };

        border.Tapped += (_, _) => WidgetClicked?.Invoke("music");
        return border;
    }

    private BitmapImage? TryDecodeArt(string? dataUrl)
    {
        if (string.IsNullOrEmpty(dataUrl))
        {
            _lastArtUrl = null;
            _cachedArt = null;
            return null;
        }
        if (dataUrl == _lastArtUrl && _cachedArt is not null)
        {
            return _cachedArt;
        }
        try
        {
            var comma = dataUrl.IndexOf(',');
            var b64 = comma >= 0 ? dataUrl[(comma + 1)..] : dataUrl;
            var bytes = Convert.FromBase64String(b64);
            var stream = new InMemoryRandomAccessStream();
            using (var writer = new DataWriter(stream.GetOutputStreamAt(0)))
            {
                writer.WriteBytes(bytes);
                _ = writer.StoreAsync().AsTask();
            }
            var bmp = new BitmapImage();
            bmp.SetSource(stream);
            _lastArtUrl = dataUrl;
            _cachedArt = bmp;
            return bmp;
        }
        catch
        {
            return null;
        }
    }

    private static string WeatherGlyphFor(string? condition) => condition switch
    {
        "ClearDay" => "\uE706",
        "ClearNight" => "\uE708",
        "PartlyCloudyDay" => "\uE753",
        "PartlyCloudyNight" => "\uE708",
        "Cloudy" => "\uE753",
        "Fog" => "\uE753",
        "Drizzle" or "Rain" => "\uE9C4",
        "Snow" => "\uE9C8",
        "Thunderstorm" => "\uE945",
        _ => "\uE753"
    };
}
