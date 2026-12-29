using Catget.Settings.Models;
using Catget.Settings.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Catget.Settings.Pages;

public sealed partial class AboutPage : Page, ISettingsPage
{
    private MainWindow? _host;

    public AboutPage()
    {
        InitializeComponent();
    }

    public void AttachHost(MainWindow host) => _host = host;

    public void ApplyState(SettingsStatePayload state)
    {
        var t = UiStrings.For(state.Config.General.Language);
        var ver = string.IsNullOrWhiteSpace(state.Update.CurrentVersion) ? state.Version : state.Update.CurrentVersion;
        var status = state.Update.Status;
        var busy = status is "checking" or "downloading" or "installing";

        VersionBadge.Text = $"v{ver}";
        TaglineText.Text = t.AboutTagline;
        UpdatesHeader.Text = t.SectionUpdates;
        UpdateStatusCard.Header = $"v{ver}";
        UpdateStatusCard.Description = status == "error" && !string.IsNullOrEmpty(state.Update.Error)
            ? state.Update.Error
            : state.Update.CheckedAt ?? string.Empty;

        UpdateSpinner.IsActive = busy;
        UpdateSpinner.Visibility = busy ? Visibility.Visible : Visibility.Collapsed;
        UpdateBadgeText.Text = t.UpdateBadge(status, state.Update.LatestVersion);

        CheckUpdatesBtn.Content = t.CheckUpdates;
        CheckUpdatesBtn.IsEnabled = !busy;
        InstallUpdateBtn.Content = t.InstallUpdate;
        InstallUpdateBtn.Visibility = status == "update_available" && !string.IsNullOrEmpty(state.Update.DownloadUrl)
            ? Visibility.Visible
            : Visibility.Collapsed;
        ViewReleaseBtn.Content = t.ViewRelease;
        ViewReleaseBtn.Visibility = !string.IsNullOrEmpty(state.Update.ReleaseUrl)
            ? Visibility.Visible
            : Visibility.Collapsed;

        var rawNotes = state.Update.ReleaseNotes;
        var hasReleaseUrl = !string.IsNullOrWhiteSpace(state.Update.ReleaseUrl);
        if (!string.IsNullOrWhiteSpace(rawNotes) || hasReleaseUrl)
        {
            var cleanedLines = (rawNotes ?? string.Empty)
                .Split('\n')
                .Select(l => l.TrimEnd('\r'))
                .Where(l => !l.TrimStart().StartsWith("**Full Changelog**", StringComparison.OrdinalIgnoreCase)
                         && !l.TrimStart().StartsWith("Full Changelog:", StringComparison.OrdinalIgnoreCase))
                .ToList();
            var cleaned = string.Join("\n", cleanedLines).Trim();

            ReleaseNotesText.Text = cleaned;
            ReleaseNotesText.Visibility = string.IsNullOrWhiteSpace(cleaned) ? Visibility.Collapsed : Visibility.Visible;

            var targetUrl = hasReleaseUrl
                ? state.Update.ReleaseUrl!
                : "https://github.com/vgKatze/catget/releases";
            if (Uri.TryCreate(targetUrl, UriKind.Absolute, out var uri))
            {
                FullChangelogLink.NavigateUri = uri;
                FullChangelogLink.Content = t.FullChangelog;
                FullChangelogLink.Visibility = Visibility.Visible;
            }
            else
            {
                FullChangelogLink.Visibility = Visibility.Collapsed;
            }

            ReleaseNotesCard.Visibility = Visibility.Visible;
        }
        else
        {
            ReleaseNotesCard.Visibility = Visibility.Collapsed;
        }

        PrivacyHeader.Text = t.SectionPrivacy;
        PrivacyCard.Header = t.PrivacyTitle;
        PrivacyCard.Description = t.PrivacyBody;

        FilesHeader.Text = t.SectionFiles;
        ConfigFileCard.Header = t.ConfigLabel;
        ConfigFileCard.Description = state.ConfigPath;
        OpenConfigBtn.Content = t.OpenFolder;
        CacheFileCard.Header = t.CacheLabel;
        CacheFileCard.Description = state.LyricsCachePath;
        OpenCacheBtn.Content = t.OpenFolder;
    }

    private void OnCheckUpdatesClick(object sender, RoutedEventArgs e) => _host?.Bridge.SendSimple("checkForUpdates");
    private void OnInstallUpdateClick(object sender, RoutedEventArgs e) => _host?.Bridge.SendSimple("installUpdate");
    private void OnViewReleaseClick(object sender, RoutedEventArgs e) => _host?.Bridge.SendSimple("openReleaseUrl");
    private void OnOpenConfigClick(object sender, RoutedEventArgs e) => _host?.Bridge.SendSimple("openConfigFile");
    private void OnOpenCacheClick(object sender, RoutedEventArgs e) => _host?.Bridge.SendSimple("openLyricsCache");
}
