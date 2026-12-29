using Catget.Settings.Models;
using Catget.Settings.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Catget.Settings.Pages;

public sealed partial class GeneralPage : Page, ISettingsPage
{
    private MainWindow? _host;
    private SettingsStatePayload? _state;
    private bool _suppress;

    public GeneralPage()
    {
        InitializeComponent();
        PreviewCard.WidgetClicked += tag => _host?.NavigateToTag(tag);
        OpacitySlider.Formatter = v => $"{Math.Round(v * 100)}%";
    }

    public void AttachHost(MainWindow host) => _host = host;

    public void ApplyState(SettingsStatePayload state)
    {
        _state = state;
        _suppress = true;

        var t = UiStrings.For(state.Config.General.Language);
        AppearanceHeader.Text = t.SectionAppearance;
        TaskbarHeader.Text = t.SectionTaskbar;
        AdvancedHeader.Text = t.SectionAdvanced;

        LanguageCard.Header = t.Language;
        LanguageCard.Description = t.LanguageDesc;
        ThemeCard.Header = t.Theme;
        ThemeCard.Description = t.ThemeDesc;
        ThemeAutoItem.Content = t.Auto;
        ThemeDarkItem.Content = t.Dark;
        ThemeLightItem.Content = t.Light;

        EditModeCard.Header = t.EditMode;
        EditModeCard.Description = t.EditModeDesc;
        ResetLayoutBtn.Content = t.ResetLayout;
        AutoStartCard.Header = t.AutoStart;
        AutoStartCard.Description = t.AutoStartDesc;

        DisplayCard.Header = t.Display;
        MonPrimary.Content = t.Primary;
        Mon0.Content = t.Display1;
        Mon1.Content = t.Display2;
        MonAll.Content = t.AllDisplays;

        OpacitySlider.Header = t.Opacity;
        PresetCard.Header = t.Preset;
        OpenConfigBtn.Content = t.OpenConfig;
        ResetAllBtn.Content = t.ResetAll;

        SelectComboByTag(LanguageCombo, state.Config.General.Language);
        SelectComboByTag(ThemeCombo, state.Config.General.Theme);
        SelectComboByTag(MonitorCombo, state.Config.General.Monitor);

        EditModeToggle.IsOn = state.MoveMode;
        AutoStartToggle.IsOn = state.Config.General.StartWithWindows;
        OpacitySlider.SetValueSilent(state.Config.General.Opacity);

        var allDefault = state.WeatherIsDefaultAdvanced && state.MusicIsDefaultAdvanced;
        var hasCustom = state.HasSavedWeatherCustom || state.HasSavedMusicCustom;
        PresetBtn.Content = allDefault ? t.CustomBtn : t.Normal;
        PresetBtn.IsEnabled = !allDefault || hasCustom;

        PreviewCard.UpdatePreview(state, t.PreviewTitle);
        _suppress = false;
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

    private void OnLanguageChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_suppress || _host is null) return;
        if (LanguageCombo.SelectedItem is ComboBoxItem item && item.Tag is string lang)
            _host.Bridge.UpdateConfig(new { general = new { language = lang } }, true);
    }

    private void OnThemeChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_suppress || _host is null) return;
        if (ThemeCombo.SelectedItem is ComboBoxItem item && item.Tag is string theme)
            _host.Bridge.UpdateConfig(new { general = new { theme } }, true);
    }

    private void OnMonitorChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_suppress || _host is null) return;
        if (MonitorCombo.SelectedItem is ComboBoxItem item && item.Tag is string monitor)
            _host.Bridge.UpdateConfig(new { general = new { monitor } }, true);
    }

    private void OnEditModeToggled(object sender, RoutedEventArgs e)
    {
        if (_suppress || _host is null) return;
        _host.Bridge.SendSimple("toggleMoveMode");
    }

    private void OnAutoStartToggled(object sender, RoutedEventArgs e)
    {
        if (_suppress || _host is null) return;
        _host.Bridge.SendSimple("toggleStartup");
    }

    private void OnResetLayoutClick(object sender, RoutedEventArgs e)
    {
        if (_host is null || _state is null) return;
        _host.Bridge.SendSimple("resetLayout");
        _host.ShowToast(UiStrings.For(_state.Config.General.Language).ResetDone);
    }

    private void OnOpacityDragging(double value)
    {
        if (_suppress || _host is null) return;
        _host.Bridge.UpdateConfig(new { general = new { opacity = value } }, false);
    }

    private void OnOpacityCommitted(double value)
    {
        if (_suppress || _host is null) return;
        _host.Bridge.UpdateConfig(new { general = new { opacity = value } }, true);
    }

    private void OnPresetClick(object sender, RoutedEventArgs e)
    {
        _host?.Bridge.ToggleAdvancedPreset("all");
    }

    private void OnOpenConfigClick(object sender, RoutedEventArgs e)
    {
        _host?.Bridge.SendSimple("openConfigFile");
    }

    private async void OnResetAllClick(object sender, RoutedEventArgs e)
    {
        if (_host is null || _state is null) return;
        var t = UiStrings.For(_state.Config.General.Language);
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = t.ResetModalTitle,
            Content = t.ResetModalBody,
            PrimaryButtonText = t.ResetLayout,
            CloseButtonText = t.Cancel,
            DefaultButton = ContentDialogButton.Close
        };

        var result = await dialog.ShowAsync();
        if (result == ContentDialogResult.Primary)
        {
            _host.Bridge.SendSimple("resetDefaults");
            _host.ShowToast(t.ResetDone);
        }
    }
}
