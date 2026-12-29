using Catget.Settings.Models;
using Catget.Settings.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Catget.Settings.Pages;

public sealed partial class MusicPage : Page, ISettingsPage
{
    private MainWindow? _host;
    private SettingsStatePayload? _state;
    private bool _suppress;

    public MusicPage()
    {
        InitializeComponent();
        PreviewCard.WidgetClicked += tag => _host?.NavigateToTag(tag);

        LyricOffsetSlider.Formatter = v => $"{(v > 0 ? "+" : "")}{Math.Round(v)} ms";
        ArtSizeSlider.Formatter = v => $"{Math.Round(v)} px";
        XSlider.Formatter = v => $"{Math.Round(v)} px";
        WidthSlider.Formatter = v => $"{Math.Round(v)} px";
        ScaleSlider.Formatter = v => $"{Math.Round(v * 100)}%";
        PaddingSlider.Formatter = v => $"{Math.Round(v)} px";
        FontSlider.Formatter = v => $"{v:0.0} pt";
    }

    public void AttachHost(MainWindow host) => _host = host;

    public void ApplyState(SettingsStatePayload state)
    {
        _state = state;
        _suppress = true;

        var t = UiStrings.For(state.Config.General.Language);
        PlaybackHeader.Text = t.SectionMusicPlayback;
        ResyncBtn.Content = t.Resync;
        EnabledCard.Header = t.Enabled;
        LyricsCard.Header = t.SyncedLyrics;
        LyricsCard.Description = t.SyncedLyricsDesc;
        SideCard.Header = t.Side;
        SideLeft.Content = t.Left;
        SideRight.Content = t.Right;

        MediaHeader.Text = t.SectionMusicMedia;
        PlayerCard.Header = t.Player;
        PlayerAny.Content = t.AnyApp;
        PlayerCustom.Content = t.Custom;
        FilterApplyBtn.Content = t.Apply;
        EqLabel.Text = t.EqSource;
        EqApplyBtn.Content = t.Apply;

        SurfaceHeader.Text = t.SectionMusicSurface;
        BgCard.Header = t.Fill;
        BorderCard.Header = t.Border;
        AdvancedHeader.Text = t.SectionAdvanced;

        PresetCard.Header = t.Preset;
        PresetBtn.Content = state.MusicIsDefaultAdvanced ? t.CustomBtn : t.Normal;
        PresetBtn.IsEnabled = !state.MusicIsDefaultAdvanced || state.HasSavedMusicCustom;

        LyricOffsetSlider.Header = t.SliderLyricOffset;
        ArtSizeSlider.Header = t.SliderAlbumArt;
        LyricsWidthSlider.Header = t.SliderLyricsWidth;
        LyricsWidthSlider.Formatter = v => v <= 0 ? t.Auto : $"{Math.Round(v)} px";
        XSlider.Header = t.SliderX;
        WidthSlider.Header = t.SliderWidth;
        ScaleSlider.Header = t.SliderScale;
        PaddingSlider.Header = t.SliderPadding;
        FontSlider.Header = t.SliderFontSize;

        EnabledToggle.IsOn = state.Config.Music.Enabled;
        LyricsToggle.IsOn = state.Config.Music.ShowLyricsOnTaskbar;
        BgToggle.IsOn = state.Config.Music.ShowBackground;
        BorderToggle.IsOn = state.Config.Music.ShowBorder;

        var isLeft = state.Config.Music.Slot is "auto_left" or "left";
        SelectComboByTag(SideCombo, isLeft ? "left" : "right");
        SelectComboByTag(PlayerCombo, state.Config.Music.MediaSourceMode);

        CustomFilterPanel.Visibility = state.Config.Music.MediaSourceMode == "custom"
            ? Visibility.Visible
            : Visibility.Collapsed;

        if (!FilterBox.FocusState.Equals(FocusState.Keyboard))
            FilterBox.Text = state.Config.Music.MediaAppFilter;

        BuildMediaChips(state);
        BuildEqOptions(state, t);

        if (!EqDraftBox.FocusState.Equals(FocusState.Keyboard))
        {
            EqDraftBox.Text = state.Config.Music.EqAudioSource.StartsWith("app:", StringComparison.OrdinalIgnoreCase)
                ? state.Config.Music.EqAudioSource[4..]
                : string.Empty;
        }

        LyricOffsetSlider.SetValueSilent(state.Config.Music.LyricOffsetMs);
        ArtSizeSlider.SetValueSilent(state.Config.Music.AlbumArtSize);
        LyricsWidthSlider.SetValueSilent(state.Config.Music.MaxLyricsWidth);
        XSlider.SetValueSilent(state.Config.Music.OffsetX);
        WidthSlider.SetValueSilent(state.Config.Music.MaxWidth);
        ScaleSlider.SetValueSilent(state.Config.Music.Scale);
        PaddingSlider.SetValueSilent(state.Config.Music.Padding);
        FontSlider.SetValueSilent(state.Config.Music.FontSize);

        PreviewCard.UpdatePreview(state, t.PreviewTitle);
        _suppress = false;
    }

    private void BuildMediaChips(SettingsStatePayload state)
    {
        MediaChipsPanel.Children.Clear();
        var current = state.Config.Music.MediaAppFilter ?? string.Empty;
        foreach (var app in state.AvailableMediaApps.Take(6))
        {
            var isChecked = current.Contains(app.DisplayName, StringComparison.OrdinalIgnoreCase);
            var chip = new ToggleButton
            {
                Content = app.DisplayName,
                IsChecked = isChecked
            };
            var token = app.DisplayName;
            chip.Click += (_, _) => ToggleFilterChip(token);
            MediaChipsPanel.Children.Add(chip);
        }
    }

    private void ToggleFilterChip(string token)
    {
        if (_host is null || _state is null) return;
        var parts = (_state.Config.Music.MediaAppFilter ?? string.Empty)
            .Split([',', ';'], StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
            .ToList();
        var existing = parts.FindIndex(p => p.Equals(token, StringComparison.OrdinalIgnoreCase));
        if (existing >= 0) parts.RemoveAt(existing);
        else parts.Add(token);
        var next = string.Join(", ", parts);
        FilterBox.Text = next;
        _host.Bridge.UpdateConfig(new { music = new { media_app_filter = next } }, true);
    }

    private void BuildEqOptions(SettingsStatePayload state, UiStrings t)
    {
        EqCombo.Items.Clear();
        var options = new List<(string Value, string Label)>
        {
            ("system", t.SystemAudio),
            ("active_player", t.ActivePlayer)
        };
        foreach (var app in state.AvailableAudioApps)
        {
            options.Add(($"app:{app.ExeName}", app.DisplayName));
        }

        var current = state.Config.Music.EqAudioSource;
        if (!string.IsNullOrEmpty(current) && !options.Any(o => o.Value.Equals(current, StringComparison.OrdinalIgnoreCase)))
        {
            options.Add((current, current.StartsWith("app:", StringComparison.OrdinalIgnoreCase) ? current[4..] : current));
        }

        int selected = 0;
        for (int i = 0; i < options.Count; i++)
        {
            EqCombo.Items.Add(new ComboBoxItem { Content = options[i].Label, Tag = options[i].Value });
            if (options[i].Value.Equals(current, StringComparison.OrdinalIgnoreCase)) selected = i;
        }
        EqCombo.SelectedIndex = selected;
    }

    private static void SelectComboByTag(ComboBox combo, string tag)
    {
        for (int i = 0; i < combo.Items.Count; i++)
        {
            if (combo.Items[i] is ComboBoxItem item && string.Equals(item.Tag as string, tag, StringComparison.OrdinalIgnoreCase))
            {
                combo.SelectedIndex = i;
                return;
            }
        }
    }

    private void OnResyncClick(object sender, RoutedEventArgs e)
    {
        if (_host is null || _state is null) return;
        _host.Bridge.SendSimple("resyncSpotify");
        _host.ShowToast(UiStrings.For(_state.Config.General.Language).Synced);
    }

    private void OnEnabledToggled(object sender, RoutedEventArgs e)
    {
        if (_suppress || _host is null) return;
        _host.Bridge.UpdateConfig(new { music = new { enabled = EnabledToggle.IsOn } }, true);
    }

    private void OnLyricsToggled(object sender, RoutedEventArgs e)
    {
        if (_suppress || _host is null) return;
        _host.Bridge.UpdateConfig(new { music = new { show_lyrics_on_taskbar = LyricsToggle.IsOn } }, true);
    }

    private void OnSideChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_suppress || _host is null) return;
        if (SideCombo.SelectedItem is ComboBoxItem item && item.Tag is string side)
        {
            var slot = side == "left" ? "auto_left" : "auto_right";
            _host.Bridge.UpdateConfig(new { music = new { slot } }, true);
        }
    }

    private void OnPlayerChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_suppress || _host is null) return;
        if (PlayerCombo.SelectedItem is ComboBoxItem item && item.Tag is string mode)
        {
            _host.Bridge.UpdateConfig(new { music = new { media_source_mode = mode } }, true);
        }
    }

    private void OnFilterApplyClick(object sender, RoutedEventArgs e) => ApplyFilter();

    private void OnFilterKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter) ApplyFilter();
    }

    private void ApplyFilter()
    {
        if (_host is null || _state is null) return;
        _host.Bridge.UpdateConfig(new { music = new { media_app_filter = FilterBox.Text.Trim() } }, true);
        _host.ShowToast(UiStrings.For(_state.Config.General.Language).Saved);
    }

    private void OnEqComboChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_suppress || _host is null) return;
        if (EqCombo.SelectedItem is ComboBoxItem item && item.Tag is string src)
        {
            _host.Bridge.UpdateConfig(new { music = new { eq_audio_source = src } }, true);
        }
    }

    private void OnRefreshAudioClick(object sender, RoutedEventArgs e) => _host?.Bridge.SendSimple("refreshAudioApps");
    private void OnEqApplyClick(object sender, RoutedEventArgs e) => ApplyEqDraft();

    private void OnEqDraftKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter) ApplyEqDraft();
    }

    private void ApplyEqDraft()
    {
        if (_host is null || _state is null) return;
        var trimmed = EqDraftBox.Text.Trim().ToLowerInvariant();
        var next = string.IsNullOrEmpty(trimmed) ? "system" : $"app:{trimmed}";
        _host.Bridge.UpdateConfig(new { music = new { eq_audio_source = next } }, true);
        _host.ShowToast(UiStrings.For(_state.Config.General.Language).Saved);
    }

    private void OnBgToggled(object sender, RoutedEventArgs e)
    {
        if (_suppress || _host is null) return;
        _host.Bridge.UpdateConfig(new { music = new { show_background = BgToggle.IsOn } }, true);
    }

    private void OnBorderToggled(object sender, RoutedEventArgs e)
    {
        if (_suppress || _host is null) return;
        _host.Bridge.UpdateConfig(new { music = new { show_border = BorderToggle.IsOn } }, true);
    }

    private void OnPresetClick(object sender, RoutedEventArgs e) => _host?.Bridge.ToggleAdvancedPreset("music");

    private void OnOffsetDrag(double v) => _host?.Bridge.UpdateConfig(new { music = new { lyric_offset_ms = (long)Math.Round(v) } }, false);
    private void OnOffsetCommit(double v) => _host?.Bridge.UpdateConfig(new { music = new { lyric_offset_ms = (long)Math.Round(v) } }, true);
    private void OnArtDrag(double v) => _host?.Bridge.UpdateConfig(new { music = new { album_art_size = (int)Math.Round(v) } }, false);
    private void OnArtCommit(double v) => _host?.Bridge.UpdateConfig(new { music = new { album_art_size = (int)Math.Round(v) } }, true);
    private void OnLyricsWidthDrag(double v) => _host?.Bridge.UpdateConfig(new { music = new { max_lyrics_width = (int)Math.Round(v) } }, false);
    private void OnLyricsWidthCommit(double v) => _host?.Bridge.UpdateConfig(new { music = new { max_lyrics_width = (int)Math.Round(v) } }, true);
    private void OnXDrag(double v) => _host?.Bridge.UpdateConfig(new { music = new { offset_x = (int)Math.Round(v) } }, false);
    private void OnXCommit(double v) => _host?.Bridge.UpdateConfig(new { music = new { offset_x = (int)Math.Round(v) } }, true);
    private void OnWidthDrag(double v) => _host?.Bridge.UpdateConfig(new { music = new { max_width = (int)Math.Round(v) } }, false);
    private void OnWidthCommit(double v) => _host?.Bridge.UpdateConfig(new { music = new { max_width = (int)Math.Round(v) } }, true);
    private void OnScaleDrag(double v) => _host?.Bridge.UpdateConfig(new { music = new { scale = v } }, false);
    private void OnScaleCommit(double v) => _host?.Bridge.UpdateConfig(new { music = new { scale = v } }, true);
    private void OnPaddingDrag(double v) => _host?.Bridge.UpdateConfig(new { music = new { padding = (int)Math.Round(v) } }, false);
    private void OnPaddingCommit(double v) => _host?.Bridge.UpdateConfig(new { music = new { padding = (int)Math.Round(v) } }, true);
    private void OnFontDrag(double v) => _host?.Bridge.UpdateConfig(new { music = new { font_size = v } }, false);
    private void OnFontCommit(double v) => _host?.Bridge.UpdateConfig(new { music = new { font_size = v } }, true);
}
