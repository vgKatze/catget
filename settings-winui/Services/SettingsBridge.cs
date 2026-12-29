using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using Catget.Settings.Models;
using Microsoft.UI.Dispatching;

namespace Catget.Settings.Services;

public sealed class SettingsBridge : IDisposable
{
    private static readonly JsonSerializerOptions JsonOpts = new()
    {
        PropertyNameCaseInsensitive = true
    };

    private readonly int? _port;
    private readonly string? _token;
    private readonly SemaphoreSlim _writeLock = new(1, 1);

    private TcpClient? _client;
    private StreamWriter? _writer;
    private DispatcherQueue? _dispatcher;
    private bool _disposed;

    public SettingsStatePayload CurrentState { get; private set; } = SettingsStatePayload.CreateFallback();
    public bool IsConnected => _client?.Connected == true;

    public event Action<SettingsStatePayload>? StateReceived;
    public event Action<string>? SelectTabRequested;
    public event Action? FocusRequested;
    public event Action? ShutdownRequested;

    public SettingsBridge(int? port, string? token)
    {
        _port = port;
        _token = token;
    }

    public async Task ConnectAsync(DispatcherQueue dispatcher)
    {
        _dispatcher = dispatcher;
        if (!_port.HasValue || string.IsNullOrEmpty(_token))
        {
            // Standalone preview mode (no parent catget.exe).
            StateReceived?.Invoke(CurrentState);
            return;
        }

        try
        {
            var client = new TcpClient { NoDelay = true };
            await client.ConnectAsync("127.0.0.1", _port.Value);
            var stream = client.GetStream();
            var reader = new StreamReader(stream, Encoding.UTF8, false, 8192, leaveOpen: true);
            var writer = new StreamWriter(stream, new UTF8Encoding(false), 8192, leaveOpen: true)
            {
                AutoFlush = true,
                NewLine = "\n"
            };

            _client = client;
            _writer = writer;

            await SendCommandAsync(new { type = "auth", token = _token });
            await SendCommandAsync(new { type = "ready" });

            _ = Task.Run(() => ReadLoopAsync(reader));
        }
        catch
        {
            // Keep running with fallback state if parent closed before connect.
            dispatcher.TryEnqueue(() => StateReceived?.Invoke(CurrentState));
        }
    }

    private async Task ReadLoopAsync(StreamReader reader)
    {
        try
        {
            while (!_disposed)
            {
                var line = await reader.ReadLineAsync();
                if (line is null)
                {
                    break;
                }
                if (string.IsNullOrWhiteSpace(line))
                {
                    continue;
                }

                HandleServerMessage(line);
            }
        }
        catch
        {
            // Socket closed.
        }
    }

    private void HandleServerMessage(string json)
    {
        try
        {
            using var doc = JsonDocument.Parse(json);
            if (!doc.RootElement.TryGetProperty("type", out var typeProp))
            {
                return;
            }
            var type = typeProp.GetString();
            switch (type)
            {
                case "state":
                    if (doc.RootElement.TryGetProperty("payload", out var payloadEl))
                    {
                        var payload = payloadEl.Deserialize<SettingsStatePayload>(JsonOpts);
                        if (payload is not null)
                        {
                            CurrentState = payload;
                            _dispatcher?.TryEnqueue(() => StateReceived?.Invoke(payload));
                        }
                    }
                    break;
                case "selectTab":
                    if (doc.RootElement.TryGetProperty("tab", out var tabEl))
                    {
                        var tab = tabEl.GetString();
                        if (!string.IsNullOrEmpty(tab))
                        {
                            _dispatcher?.TryEnqueue(() => SelectTabRequested?.Invoke(tab));
                        }
                    }
                    break;
                case "focus":
                    _dispatcher?.TryEnqueue(() => FocusRequested?.Invoke());
                    break;
                case "shutdown":
                    _dispatcher?.TryEnqueue(() => ShutdownRequested?.Invoke());
                    break;
            }
        }
        catch
        {
            // Ignore malformed messages.
        }
    }

    public void SendCommand(object command)
    {
        _ = SendCommandAsync(command);
    }

    public async Task SendCommandAsync(object command)
    {
        if (_writer is null || _disposed)
        {
            return;
        }
        var json = JsonSerializer.Serialize(command, JsonOpts);
        await _writeLock.WaitAsync();
        try
        {
            if (_writer is not null && !_disposed)
            {
                await _writer.WriteLineAsync(json);
            }
        }
        catch
        {
            // Ignore broken pipe during shutdown.
        }
        finally
        {
            _writeLock.Release();
        }
    }

    public void SendSimple(string type) => SendCommand(new { type });

    public void UpdateConfig(object patch, bool commit = true)
        => SendCommand(new { type = "updateConfig", patch, commit });

    public void SearchCities(string query)
        => SendCommand(new { type = "searchCities", query });

    public void SelectCity(string name, double latitude, double longitude)
        => SendCommand(new { type = "selectCity", name, latitude, longitude });

    public void ApplyCity(string city)
        => SendCommand(new { type = "applyCity", city });

    public void SetAutoLocation(bool enabled)
        => SendCommand(new { type = "setAutoLocation", enabled });

    public void ToggleAdvancedPreset(string target)
        => SendCommand(new { type = "toggleAdvancedPreset", target });

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        try { _writer?.Dispose(); } catch { }
        try { _client?.Dispose(); } catch { }
        _writeLock.Dispose();
    }
}
