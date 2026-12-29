using Catget.Settings.Models;
using Catget.Settings.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Catget.Settings.Pages;

public sealed partial class WeatherPage : Page, ISettingsPage
{
    private MainWindow? _host;
    private SettingsStatePayload? _state;
    private bool _suppress;
    private bool _cityEditing;

    public WeatherPage()
    {
        InitializeComponent();
        PreviewCard.WidgetClicked += tag => _host?.NavigateToTag(tag);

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
        SourceHeader.Text = t.SectionWeatherSource;
        LocationHeader.Text = t.SectionWeatherLocation;
        SurfaceHeader.Text = t.SectionWeatherSurface;
        LayoutHeader.Text = t.SectionWeatherLayout;
        AdvancedHeader.Text = t.SectionAdvanced;

        EnabledCard.Header = t.Enabled;
        ProviderCard.Header = t.Provider;
        CityCard.Header = t.City;
        CityBox.PlaceholderText = t.CityPlaceholder;
        ApplyCityBtn.Content = t.Apply;
        AutoLocCard.Header = t.AutoLocation;
        AutoLocCard.Description = state.Locating
            ? t.Locating
            : !string.IsNullOrEmpty(state.LocationError)
                ? $"{t.LocationError}: {state.LocationError}"
                : string.Empty;
        LocateBtnText.Text = t.Locate;
        LocateSpinner.IsActive = state.Locating;
        LocateSpinner.Visibility = state.Locating ? Visibility.Visible : Visibility.Collapsed;
        LocateBtn.IsEnabled = !state.Locating;

        CitySearchSpinner.IsActive = state.CitySearchLoading;
        CitySearchSpinner.Visibility = state.CitySearchLoading ? Visibility.Visible : Visibility.Collapsed;
        if (!_cityEditing && !CityBox.FocusState.Equals(FocusState.Keyboard))
        {
            CityBox.Text = state.Config.Weather.City;
        }
        CityBox.ItemsSource = state.CitySuggestions.Count > 0 ? state.CitySuggestions : null;

        BgCard.Header = t.Fill;
        BorderCard.Header = t.Border;
        UnitsCard.Header = t.Units;
        SideCard.Header = t.Side;
        SideLeft.Content = t.Left;
        SideRight.Content = t.Right;
        RefreshBtn.Content = t.Refresh;

        PresetCard.Header = t.Preset;
        PresetBtn.Content = state.WeatherIsDefaultAdvanced ? t.CustomBtn : t.Normal;
        PresetBtn.IsEnabled = !state.WeatherIsDefaultAdvanced || state.HasSavedWeatherCustom;

        RefreshSlider.Header = t.SliderRefresh;
        RefreshSlider.Formatter = v => $"{Math.Round(v)} {t.MinutesSuffix}";
        XSlider.Header = t.SliderX;
        WidthSlider.Header = t.SliderWidth;
        ScaleSlider.Header = t.SliderScale;
        PaddingSlider.Header = t.SliderPadding;
        FontSlider.Header = t.SliderFontSize;

        EnabledToggle.IsOn = state.Config.Weather.Enabled;
        AutoLocToggle.IsOn = state.Config.Weather.AutoLocation;
        BgToggle.IsOn = state.Config.Weather.ShowBackground;
        BorderToggle.IsOn = state.Config.Weather.ShowBorder;

        SelectComboByTag(ProviderCombo, state.Config.Weather.Provider);
        SelectComboByTag(UnitsCombo, state.Config.Weather.Units);
        var isLeft = state.Config.Weather.Slot is "auto_left" or "left";
        SelectComboByTag(SideCombo, isLeft ? "left" : "right");

        RefreshSlider.SetValueSilent(state.Config.Weather.RefreshMinutes);
        XSlider.SetValueSilent(state.Config.Weather.OffsetX);
        WidthSlider.SetValueSilent(state.Config.Weather.MaxWidth);
        ScaleSlider.SetValueSilent(state.Config.Weather.Scale);
        PaddingSlider.SetValueSilent(state.Config.Weather.Padding);
        FontSlider.SetValueSilent(state.Config.Weather.FontSize);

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

    private void OnEnabledToggled(object sender, RoutedEventArgs e)
    {
        if (_suppress || _host is null) return;
        _host.Bridge.UpdateConfig(new { weather = new { enabled = EnabledToggle.IsOn } }, true);
    }

    private void OnProviderChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_suppress || _host is null) return;
        if (ProviderCombo.SelectedItem is ComboBoxItem item && item.Tag is string provider)
            _host.Bridge.UpdateConfig(new { weather = new { provider } }, true);
    }

    private void OnCityTextChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args)
    {
        if (_suppress || _host is null) return;
        if (args.Reason == AutoSuggestionBoxTextChangeReason.UserInput)
        {
            _cityEditing = true;
            var q = sender.Text.Trim();
            if (q.Length >= 2) _host.Bridge.SearchCities(q);
            else _host.Bridge.SendSimple("clearCitySearch");
        }
    }

    private void OnCitySuggestionChosen(AutoSuggestBox sender, AutoSuggestBoxSuggestionChosenEventArgs args)
    {
        if (_host is null) return;
        if (args.SelectedItem is CitySuggestion sug)
        {
            _cityEditing = false;
            sender.Text = sug.Name;
            _host.Bridge.SelectCity(sug.Name, sug.Latitude, sug.Longitude);
        }
    }

    private void OnCityQuerySubmitted(AutoSuggestBox sender, AutoSuggestBoxQuerySubmittedEventArgs args)
    {
        if (_host is null) return;
        _cityEditing = false;
        if (args.ChosenSuggestion is CitySuggestion sug)
        {
            _host.Bridge.SelectCity(sug.Name, sug.Latitude, sug.Longitude);
        }
        else if (!string.IsNullOrWhiteSpace(args.QueryText))
        {
            _host.Bridge.ApplyCity(args.QueryText.Trim());
        }
    }

    private void OnApplyCityClick(object sender, RoutedEventArgs e)
    {
        if (_host is null || string.IsNullOrWhiteSpace(CityBox.Text)) return;
        _cityEditing = false;
        _host.Bridge.ApplyCity(CityBox.Text.Trim());
        if (_state is not null) _host.ShowToast(UiStrings.For(_state.Config.General.Language).Saved);
    }

    private async Task<bool> EnsureLocationConsentAsync()
    {
        if (_host is null || _state is null) return false;
        if (_state.Config.Weather.LocationConsentGranted) return true;

        var t = UiStrings.For(_state.Config.General.Language);
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = t.LocationModalTitle,
            Content = t.LocationModalBody,
            PrimaryButtonText = t.Allow,
            CloseButtonText = t.Cancel,
            DefaultButton = ContentDialogButton.Primary
        };
        var res = await dialog.ShowAsync();
        if (res == ContentDialogResult.Primary)
        {
            _host.Bridge.SendSimple("grantLocationConsent");
            return true;
        }
        return false;
    }

    private async void OnLocateClick(object sender, RoutedEventArgs e)
    {
        if (_host is null) return;
        if (await EnsureLocationConsentAsync())
        {
            _host.Bridge.SendSimple("detectLocation");
        }
    }

    private async void OnAutoLocToggled(object sender, RoutedEventArgs e)
    {
        if (_suppress || _host is null) return;
        if (!AutoLocToggle.IsOn)
        {
            _host.Bridge.SetAutoLocation(false);
            return;
        }
        if (await EnsureLocationConsentAsync())
        {
            _host.Bridge.SetAutoLocation(true);
        }
        else
        {
            _suppress = true;
            AutoLocToggle.IsOn = false;
            _suppress = false;
        }
    }

    private void OnBgToggled(object sender, RoutedEventArgs e)
    {
        if (_suppress || _host is null) return;
        _host.Bridge.UpdateConfig(new { weather = new { show_background = BgToggle.IsOn } }, true);
    }

    private void OnBorderToggled(object sender, RoutedEventArgs e)
    {
        if (_suppress || _host is null) return;
        _host.Bridge.UpdateConfig(new { weather = new { show_border = BorderToggle.IsOn } }, true);
    }

    private void OnUnitsChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_suppress || _host is null) return;
        if (UnitsCombo.SelectedItem is ComboBoxItem item && item.Tag is string units)
            _host.Bridge.UpdateConfig(new { weather = new { units } }, true);
    }

    private void OnSideChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_suppress || _host is null) return;
        if (SideCombo.SelectedItem is ComboBoxItem item && item.Tag is string side)
        {
            var slot = side == "left" ? "auto_left" : "auto_right";
            _host.Bridge.UpdateConfig(new { weather = new { slot } }, true);
        }
    }

    private void OnRefreshClick(object sender, RoutedEventArgs e)
    {
        if (_host is null || _state is null) return;
        _host.Bridge.SendSimple("refreshWeather");
        _host.ShowToast(UiStrings.For(_state.Config.General.Language).Refreshed);
    }

    private void OnPresetClick(object sender, RoutedEventArgs e) => _host?.Bridge.ToggleAdvancedPreset("weather");

    private void OnRefreshDrag(double v) => _host?.Bridge.UpdateConfig(new { weather = new { refresh_minutes = (int)Math.Round(v) } }, false);
    private void OnRefreshCommit(double v) => _host?.Bridge.UpdateConfig(new { weather = new { refresh_minutes = (int)Math.Round(v) } }, true);
    private void OnXDrag(double v) => _host?.Bridge.UpdateConfig(new { weather = new { offset_x = (int)Math.Round(v) } }, false);
    private void OnXCommit(double v) => _host?.Bridge.UpdateConfig(new { weather = new { offset_x = (int)Math.Round(v) } }, true);
    private void OnWidthDrag(double v) => _host?.Bridge.UpdateConfig(new { weather = new { max_width = (int)Math.Round(v) } }, false);
    private void OnWidthCommit(double v) => _host?.Bridge.UpdateConfig(new { weather = new { max_width = (int)Math.Round(v) } }, true);
    private void OnScaleDrag(double v) => _host?.Bridge.UpdateConfig(new { weather = new { scale = v } }, false);
    private void OnScaleCommit(double v) => _host?.Bridge.UpdateConfig(new { weather = new { scale = v } }, true);
    private void OnPaddingDrag(double v) => _host?.Bridge.UpdateConfig(new { weather = new { padding = (int)Math.Round(v) } }, false);
    private void OnPaddingCommit(double v) => _host?.Bridge.UpdateConfig(new { weather = new { padding = (int)Math.Round(v) } }, true);
    private void OnFontDrag(double v) => _host?.Bridge.UpdateConfig(new { weather = new { font_size = v } }, false);
    private void OnFontCommit(double v) => _host?.Bridge.UpdateConfig(new { weather = new { font_size = v } }, true);
}
