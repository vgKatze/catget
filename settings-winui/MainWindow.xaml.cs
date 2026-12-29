using System.Runtime.InteropServices;
using Catget.Settings.Models;
using Catget.Settings.Pages;
using Catget.Settings.Services;
using Microsoft.UI;
using Microsoft.UI.Composition.SystemBackdrops;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using Microsoft.UI.Xaml.Navigation;
using Windows.Graphics;
using WinRT.Interop;

namespace Catget.Settings;

public sealed partial class MainWindow : Window
{
    public SettingsBridge Bridge { get; }
    public SettingsStatePayload CurrentState { get; private set; }
    public bool AllowClose { get; set; }

    private readonly AppWindow _appWindow;
    private readonly IntPtr _hwnd;
    private DispatcherTimer? _toastTimer;
    private string _activeTag = "general";

    private sealed record SearchEntry(string Label, string TabTag, string Keywords)
    {
        public override string ToString() => Label;
    }

    public MainWindow(SettingsBridge bridge)
    {
        Bridge = bridge;
        CurrentState = bridge.CurrentState;

        InitializeComponent();

        _hwnd = WindowNative.GetWindowHandle(this);
        var windowId = Win32Interop.GetWindowIdFromWindow(_hwnd);
        _appWindow = AppWindow.GetFromWindowId(windowId);

        SystemBackdrop = new MicaBackdrop { Kind = MicaKind.Base };
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);

        ConfigureWindowBounds();
        ApplyTheme(CurrentState.ResolvedTheme);
        ApplyLocalization();

        NavView.SelectedItem = NavGeneral;

        Bridge.StateReceived += OnStateReceived;
        Bridge.SelectTabRequested += NavigateToTag;
        Bridge.FocusRequested += BringToFront;
        Bridge.ShutdownRequested += OnShutdownRequested;

        Closed += (_, _) => Bridge.Dispose();
    }

    private void ConfigureWindowBounds()
    {
        const int targetW = 860;
        const int targetH = 700;
        var display = DisplayArea.GetFromWindowId(_appWindow.Id, DisplayAreaFallback.Primary);
        var work = display.WorkArea;
        var w = Math.Min(targetW, Math.Max(720, work.Width - 60));
        var h = Math.Min(targetH, Math.Max(560, work.Height - 60));
        var x = work.X + (work.Width - w) / 2;
        var y = work.Y + (work.Height - h) / 2;
        _appWindow.MoveAndResize(new RectInt32(x, y, w, h));
        _appWindow.Title = "Catget Settings";

        var icoPath = Path.Combine(AppContext.BaseDirectory, "Assets", "app-icon.ico");
        if (File.Exists(icoPath))
        {
            _appWindow.SetIcon(icoPath);
        }
    }

    private void OnStateReceived(SettingsStatePayload payload)
    {
        CurrentState = payload;
        ApplyTheme(payload.ResolvedTheme);
        ApplyLocalization();

        if (ContentFrame.Content is ISettingsPage page)
        {
            page.ApplyState(payload);
        }
    }

    private void ApplyTheme(string? resolvedTheme)
    {
        var isDark = !string.Equals(resolvedTheme, "light", StringComparison.OrdinalIgnoreCase);
        RootGrid.RequestedTheme = isDark ? ElementTheme.Dark : ElementTheme.Light;

        var titleBar = _appWindow.TitleBar;
        if (titleBar is not null)
        {
            titleBar.ButtonBackgroundColor = Colors.Transparent;
            titleBar.ButtonInactiveBackgroundColor = Colors.Transparent;
            titleBar.ButtonForegroundColor = isDark ? Colors.White : Colors.Black;
            titleBar.ButtonInactiveForegroundColor = isDark
                ? Windows.UI.Color.FromArgb(140, 255, 255, 255)
                : Windows.UI.Color.FromArgb(140, 0, 0, 0);
        }
    }

    private void ApplyLocalization()
    {
        var t = UiStrings.For(CurrentState.Config.General.Language);
        TitleText.Text = t.WindowTitle;
        _appWindow.Title = t.WindowTitle;
        NavGeneral.Content = t.NavGeneral;
        NavWeather.Content = t.NavWeather;
        NavMusic.Content = t.NavMusic;
        NavAbout.Content = t.NavAbout;
        UpdatePageHeader(t);
    }

    private void UpdatePageHeader(UiStrings t)
    {
        PageHeader.Text = _activeTag switch
        {
            "weather" => t.NavWeather,
            "music" => t.NavMusic,
            "about" => t.NavAbout,
            _ => t.NavGeneral
        };
    }

    public void NavigateToTag(string tag)
    {
        var targetItem = tag switch
        {
            "weather" => NavWeather,
            "music" => NavMusic,
            "about" => NavAbout,
            _ => NavGeneral
        };
        if (!ReferenceEquals(NavView.SelectedItem, targetItem))
        {
            NavView.SelectedItem = targetItem;
        }
        else
        {
            NavigateFrame(tag);
        }
    }

    private void OnPaneToggleClick(object sender, RoutedEventArgs e)
    {
        NavView.IsPaneOpen = !NavView.IsPaneOpen;
    }

    private void OnPaneClosing(NavigationView sender, NavigationViewPaneClosingEventArgs args)
    {
        AnimateSearchOpacity(0.0, () => SearchBox.Visibility = Visibility.Collapsed);
        NavGeneral.Margin = new Thickness(0, 40, 0, 0);
        var compact = new Thickness(0);
        NavWeather.Margin = compact;
        NavMusic.Margin = compact;
        NavAbout.Margin = compact;
    }

    private void OnPaneOpening(NavigationView sender, object args)
    {
        SearchBox.Visibility = Visibility.Visible;
        AnimateSearchOpacity(1.0, null);
        var expanded = new Thickness(12, 0, 0, 0);
        NavGeneral.Margin = expanded;
        NavWeather.Margin = expanded;
        NavMusic.Margin = expanded;
        NavAbout.Margin = expanded;
    }

    private void AnimateSearchOpacity(double target, Action? onComplete)
    {
        var anim = new DoubleAnimation
        {
            To = target,
            Duration = new Duration(TimeSpan.FromMilliseconds(150))
        };
        var sb = new Storyboard();
        Storyboard.SetTarget(anim, SearchBox);
        Storyboard.SetTargetProperty(anim, "Opacity");
        sb.Children.Add(anim);
        if (onComplete is not null)
        {
            sb.Completed += (_, _) => onComplete();
        }
        sb.Begin();
    }

    private void OnNavSelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (args.SelectedItemContainer?.Tag is string tag)
        {
            NavigateFrame(tag);
        }
    }

    private void NavigateFrame(string tag)
    {
        var pageType = tag switch
        {
            "weather" => typeof(WeatherPage),
            "music" => typeof(MusicPage),
            "about" => typeof(AboutPage),
            _ => typeof(GeneralPage)
        };

        if (ContentFrame.CurrentSourcePageType == pageType) return;

        _activeTag = tag;
        UpdatePageHeader(UiStrings.For(CurrentState.Config.General.Language));
        ContentFrame.Navigate(pageType, null, new EntranceNavigationTransitionInfo());
    }

    private void OnFrameNavigated(object sender, NavigationEventArgs e)
    {
        if (e.Content is ISettingsPage page)
        {
            page.AttachHost(this);
            page.ApplyState(CurrentState);
        }

        var tag = e.SourcePageType == typeof(WeatherPage) ? "weather"
            : e.SourcePageType == typeof(MusicPage) ? "music"
            : e.SourcePageType == typeof(AboutPage) ? "about"
            : "general";
        _activeTag = tag;
        UpdatePageHeader(UiStrings.For(CurrentState.Config.General.Language));
    }

    public void ShowToast(string message)
    {
        StatusToast.Title = message;
        StatusToast.IsOpen = true;

        _toastTimer?.Stop();
        _toastTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1.8) };
        _toastTimer.Tick += (_, _) =>
        {
            StatusToast.IsOpen = false;
            _toastTimer?.Stop();
        };
        _toastTimer.Start();
    }

    private IEnumerable<SearchEntry> GetSearchIndex()
    {
        var t = UiStrings.For(CurrentState.Config.General.Language);
        return
        [
            new(t.NavGeneral, "general", "general genel"),
            new(t.Language, "general", "language dil english turkce türkçe tr en"),
            new(t.Theme, "general", "theme tema dark light auto koyu acik açık otomatik mica"),
            new(t.EditMode, "general", "edit mode move resize drag duzenle düzenle tasi taşı boyut"),
            new(t.ResetLayout, "general", "reset layout sifirla sıfırla yerlesim yerleşim"),
            new(t.AutoStart, "general", "start windows startup autostart baslangic başlangıç oto"),
            new(t.Display, "general", "display monitor screen ekran monitor monitör"),
            new(t.Opacity, "general", "opacity transparency saydamlik saydamlık seffaflik şeffaflık"),
            new(t.OpenConfig, "general", "open config file toml ayar dosyasi dosyası"),
            new(t.ResetAll, "general", "reset all defaults varsayilan varsayılan sifirla sıfırla"),
            new(t.NavWeather, "weather", "weather hava durumu forecast"),
            new(t.Provider, "weather", "provider saglayici sağlayıcı open meteo met norway wttr"),
            new(t.City, "weather", "city sehir şehir location konum"),
            new(t.AutoLocation, "weather", "auto location gps locate konum oto"),
            new(t.Units, "weather", "units birim celsius fahrenheit derece c f"),
            new(t.Side, "weather", "side anchor left right taraf sol sag sağ"),
            new(t.Refresh, "weather", "refresh yenile weather hava"),
            new(t.SliderRefresh, "weather", "refresh interval minutes yenileme siklik sıklık dakika"),
            new(t.Fill, "weather", "background fill arka plan dolgu glass"),
            new(t.Border, "weather", "border kenarlik kenarlık"),
            new(t.NavMusic, "music", "music muzik müzik spotify media medya"),
            new(t.SyncedLyrics, "music", "lyrics sarki şarkı sozleri sözleri lrclib"),
            new(t.Player, "music", "player media source spotify any custom oynatici oynatıcı medya kaynak"),
            new(t.EqSource, "music", "visualizer eq equalizer audio source gorsellestirici görselleştirici ekolayzer ses kaynak"),
            new(t.SliderLyricOffset, "music", "lyric offset delay ms gecikme soz söz"),
            new(t.SliderAlbumArt, "music", "album art cover size kapak boyut"),
            new(t.SliderLyricsWidth, "music", "lyrics width soz söz genislik genişlik"),
            new(t.SliderScale, "music", "scale olcek ölçek width genislik genişlik padding font"),
            new(t.NavAbout, "about", "about hakkinda hakkında version surum sürüm"),
            new(t.CheckUpdates, "about", "update updates check release guncelleme güncelleme denetle"),
            new(t.PrivacyTitle, "about", "privacy gizlilik local telemetry yerel"),
            new(t.ConfigLabel, "about", "config configuration file ayar dosyasi dosyası"),
            new(t.CacheLabel, "about", "lyrics cache onbellek önbellek sozler sözler"),
        ];
    }

    private static bool MatchesSearch(SearchEntry entry, string query)
    {
        return entry.Label.Contains(query, StringComparison.CurrentCultureIgnoreCase)
            || entry.Keywords.Contains(query, StringComparison.CurrentCultureIgnoreCase);
    }

    private void OnSearchTextChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args)
    {
        if (args.Reason != AutoSuggestionBoxTextChangeReason.UserInput) return;
        var q = sender.Text.Trim();
        if (string.IsNullOrEmpty(q))
        {
            sender.ItemsSource = null;
            sender.IsSuggestionListOpen = false;
            return;
        }
        var matches = GetSearchIndex()
            .Where(x => MatchesSearch(x, q))
            .DistinctBy(x => (x.Label, x.TabTag))
            .Take(8)
            .ToList();
        sender.ItemsSource = matches;
        sender.IsSuggestionListOpen = matches.Count > 0;
    }

    private void OnSearchSuggestionChosen(AutoSuggestBox sender, AutoSuggestBoxSuggestionChosenEventArgs args)
    {
        if (args.SelectedItem is SearchEntry hit)
        {
            NavigateToTag(hit.TabTag);
            sender.IsSuggestionListOpen = false;
        }
        else if (args.SelectedItem is string label)
        {
            var found = GetSearchIndex().FirstOrDefault(x => string.Equals(x.Label, label, StringComparison.CurrentCultureIgnoreCase));
            if (found is not null)
            {
                NavigateToTag(found.TabTag);
                sender.IsSuggestionListOpen = false;
            }
        }
    }

    private void OnSearchQuerySubmitted(AutoSuggestBox sender, AutoSuggestBoxQuerySubmittedEventArgs args)
    {
        if (args.ChosenSuggestion is SearchEntry chosen)
        {
            NavigateToTag(chosen.TabTag);
            sender.IsSuggestionListOpen = false;
            sender.Text = string.Empty;
            return;
        }
        var q = args.QueryText.Trim();
        if (string.IsNullOrEmpty(q)) return;
        var hit = GetSearchIndex().FirstOrDefault(x => MatchesSearch(x, q));
        if (hit is not null)
        {
            NavigateToTag(hit.TabTag);
            sender.IsSuggestionListOpen = false;
            sender.Text = string.Empty;
        }
    }

    private void BringToFront()
    {
        try
        {
            _appWindow.Show();
            ShowWindow(_hwnd, 9 /* SW_RESTORE */);
            SetForegroundWindow(_hwnd);
        }
        catch
        {
            // Best-effort foreground activation.
        }
    }

    private void OnShutdownRequested()
    {
        AllowClose = true;
        Close();
    }

    [DllImport("user32.dll")]
    private static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hWnd);
}

public interface ISettingsPage
{
    void AttachHost(MainWindow host);
    void ApplyState(SettingsStatePayload state);
}
