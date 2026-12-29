using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;

namespace Catget.Settings.Controls;

[ContentProperty(Name = nameof(ActionContent))]
public sealed partial class SettingsCard : UserControl
{
    public static readonly DependencyProperty GlyphProperty =
        DependencyProperty.Register(nameof(Glyph), typeof(string), typeof(SettingsCard),
            new PropertyMetadata(string.Empty, OnPropertyChanged));

    public static readonly DependencyProperty HeaderProperty =
        DependencyProperty.Register(nameof(Header), typeof(string), typeof(SettingsCard),
            new PropertyMetadata(string.Empty, OnPropertyChanged));

    public static readonly DependencyProperty DescriptionProperty =
        DependencyProperty.Register(nameof(Description), typeof(string), typeof(SettingsCard),
            new PropertyMetadata(string.Empty, OnPropertyChanged));

    public static readonly DependencyProperty ActionContentProperty =
        DependencyProperty.Register(nameof(ActionContent), typeof(object), typeof(SettingsCard),
            new PropertyMetadata(null, OnPropertyChanged));

    public static readonly DependencyProperty IsInnerRowProperty =
        DependencyProperty.Register(nameof(IsInnerRow), typeof(bool), typeof(SettingsCard),
            new PropertyMetadata(false, OnPropertyChanged));

    public string Glyph
    {
        get => (string)GetValue(GlyphProperty);
        set => SetValue(GlyphProperty, value);
    }

    public string Header
    {
        get => (string)GetValue(HeaderProperty);
        set => SetValue(HeaderProperty, value);
    }

    public string Description
    {
        get => (string)GetValue(DescriptionProperty);
        set => SetValue(DescriptionProperty, value);
    }

    public object? ActionContent
    {
        get => GetValue(ActionContentProperty);
        set => SetValue(ActionContentProperty, value);
    }

    public bool IsInnerRow
    {
        get => (bool)GetValue(IsInnerRowProperty);
        set => SetValue(IsInnerRowProperty, value);
    }

    public SettingsCard()
    {
        InitializeComponent();
        UpdateVisuals();
    }

    private static void OnPropertyChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is SettingsCard card)
        {
            card.UpdateVisuals();
        }
    }

    private void UpdateVisuals()
    {
        if (CardIcon is null) return;

        CardIcon.Glyph = Glyph ?? string.Empty;
        CardIcon.Visibility = string.IsNullOrEmpty(Glyph) ? Visibility.Collapsed : Visibility.Visible;

        HeaderText.Text = Header ?? string.Empty;

        DescriptionText.Text = Description ?? string.Empty;
        DescriptionText.Visibility = string.IsNullOrWhiteSpace(Description) ? Visibility.Collapsed : Visibility.Visible;

        ActionPresenter.Content = ActionContent;

        if (IsInnerRow)
        {
            RootBorder.Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent);
            RootBorder.BorderThickness = new Thickness(0, 1, 0, 0);
            RootBorder.CornerRadius = new CornerRadius(0);
            RootBorder.MinHeight = 52;
            RootBorder.Padding = new Thickness(16, 10, 16, 10);
        }
        else
        {
            if (Application.Current.Resources.TryGetValue("CardBackgroundFillColorDefaultBrush", out var bg) && bg is Brush bgBrush)
                RootBorder.Background = bgBrush;
            RootBorder.BorderThickness = new Thickness(1);
            RootBorder.CornerRadius = new CornerRadius(4);
            RootBorder.MinHeight = 66;
            RootBorder.Padding = new Thickness(18, 14, 18, 14);
        }
    }

    private void OnRootPointerEntered(object sender, Microsoft.UI.Xaml.Input.PointerRoutedEventArgs e)
    {
        if (IsInnerRow) return;
        if (Application.Current.Resources.TryGetValue("CardBackgroundFillColorSecondaryBrush", out var bg) && bg is Brush bgBrush)
            RootBorder.Background = bgBrush;
    }

    private void OnRootPointerExited(object sender, Microsoft.UI.Xaml.Input.PointerRoutedEventArgs e)
    {
        if (IsInnerRow) return;
        if (Application.Current.Resources.TryGetValue("CardBackgroundFillColorDefaultBrush", out var bg) && bg is Brush bgBrush)
            RootBorder.Background = bgBrush;
    }
}
