using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Catget.Settings.Controls;

public sealed partial class SettingsSliderCard : UserControl
{
    public event Action<double>? ValueDragging;
    public event Action<double>? ValueCommitted;

    private bool _suppress;
    private Func<double, string>? _formatter;

    public string Header
    {
        get => HeaderText.Text;
        set => HeaderText.Text = value;
    }

    public double Minimum
    {
        get => ValueSlider.Minimum;
        set => ValueSlider.Minimum = value;
    }

    public double Maximum
    {
        get => ValueSlider.Maximum;
        set => ValueSlider.Maximum = value;
    }

    public double StepFrequency
    {
        get => ValueSlider.StepFrequency;
        set => ValueSlider.StepFrequency = value;
    }

    public bool IsInnerRow
    {
        set
        {
            if (value)
            {
                RootBorder.Background = new SolidColorBrush(Microsoft.UI.Colors.Transparent);
                RootBorder.BorderThickness = new Thickness(0, 1, 0, 0);
                RootBorder.CornerRadius = new CornerRadius(0);
            }
            else
            {
                if (Application.Current.Resources.TryGetValue("CardBackgroundFillColorDefaultBrush", out var bg) && bg is Brush bgBrush)
                    RootBorder.Background = bgBrush;
                RootBorder.BorderThickness = new Thickness(1);
                RootBorder.CornerRadius = new CornerRadius(4);
            }
        }
    }

    public Func<double, string>? Formatter
    {
        get => _formatter;
        set
        {
            _formatter = value;
            UpdateValueText(ValueSlider.Value);
        }
    }

    public SettingsSliderCard()
    {
        InitializeComponent();
    }

    public void SetValueSilent(double value)
    {
        _suppress = true;
        var clamped = Math.Clamp(value, ValueSlider.Minimum, ValueSlider.Maximum);
        ValueSlider.Value = clamped;
        UpdateValueText(clamped);
        _suppress = false;
    }

    private void UpdateValueText(double val)
    {
        ValueText.Text = _formatter is not null ? _formatter(val) : val.ToString("0");
    }

    private void OnSliderValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        UpdateValueText(e.NewValue);
        if (_suppress) return;
        ValueDragging?.Invoke(e.NewValue);
    }

    private void OnSliderPointerCaptureLost(object sender, PointerRoutedEventArgs e)
    {
        if (_suppress) return;
        ValueCommitted?.Invoke(ValueSlider.Value);
    }

    private void OnSliderKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_suppress) return;
        ValueCommitted?.Invoke(ValueSlider.Value);
    }
}
