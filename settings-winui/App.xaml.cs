using System.Diagnostics;
using Catget.Settings.Services;
using Microsoft.UI.Xaml;

namespace Catget.Settings;

public partial class App : Application
{
    public static SettingsBridge Bridge { get; private set; } = null!;
    public static MainWindow? MainWin { get; private set; }

    private readonly int? _port;
    private readonly string? _token;
    private readonly int? _parentPid;

    public App()
    {
        InitializeComponent();

        var args = Environment.GetCommandLineArgs();
        for (int i = 1; i < args.Length - 1; i++)
        {
            switch (args[i])
            {
                case "--port" when int.TryParse(args[i + 1], out var p):
                    _port = p;
                    i++;
                    break;
                case "--token":
                    _token = args[i + 1];
                    i++;
                    break;
                case "--parent-pid" when int.TryParse(args[i + 1], out var pid):
                    _parentPid = pid;
                    i++;
                    break;
            }
        }
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        Bridge = new SettingsBridge(_port, _token);
        MainWin = new MainWindow(Bridge);
        MainWin.Activate();

        _ = Bridge.ConnectAsync(MainWin.DispatcherQueue);

        if (_parentPid.HasValue && _parentPid.Value > 0)
        {
            StartParentWatch(_parentPid.Value);
        }
    }

    private static void StartParentWatch(int parentPid)
    {
        _ = Task.Run(async () =>
        {
            try
            {
                using var proc = Process.GetProcessById(parentPid);
                await proc.WaitForExitAsync();
            }
            catch
            {
                // Parent already exited or cannot be queried; ignore.
                return;
            }

            MainWin?.DispatcherQueue.TryEnqueue(() =>
            {
                MainWin.AllowClose = true;
                MainWin.Close();
            });
        });
    }
}
