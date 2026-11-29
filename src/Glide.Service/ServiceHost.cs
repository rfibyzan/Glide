using System.Runtime.InteropServices;

namespace Glide.Service;

/// <summary>
/// Minimal SCM host. <c>System.ServiceProcess.ServiceBase</c> is not part of the
/// shared framework and does not survive NativeAOT trimming, so the two calls
/// that matter are imported directly: start dispatcher and report status.
/// </summary>
internal static unsafe class ServiceHost
{
    private const uint ServiceWin32OwnProcess = 0x00000010;
    private const uint ServiceAcceptStop = 0x00000001;
    private const uint ServiceAcceptShutdown = 0x00000004;
    private const uint ServiceRunning = 0x00000004;
    private const uint ServiceStartPending = 0x00000002;
    private const uint ServiceStopPending = 0x00000003;
    private const uint ServiceStopped = 0x00000001;
    private const uint ServiceControlStop = 0x00000001;
    private const uint ServiceControlShutdown = 0x00000005;

    /// <summary>
    /// ERROR_SERVICE_SPECIFIC_ERROR: a non-zero exit the SCM counts as a
    /// failure, so the recovery actions (restart) run, as they do on a crash.
    /// </summary>
    private const uint ErrorServiceSpecificError = 1066;

    private static readonly ManualResetEventSlim StopRequested = new(false);
    private static nint _statusHandle;
    private static string _serviceName = "GlideIndex";
    private static Action<CancellationToken> _work = _ => { };

    // Set when the worker ended on its own (crashed, or found nothing to
    // index) rather than because the SCM asked the service to stop.
    private static volatile bool _workerFailed;

    public static int Run(string serviceName, Action<CancellationToken> work)
    {
        _serviceName = serviceName;
        _work = work;

        // Without these a crash on any other thread ends the process with
        // nothing in service.log, which is how a stop at 16:15 went unexplained.
        AppDomain.CurrentDomain.UnhandledException += (_, e) =>
            Log.Write($"unhandled exception, the process is ending: {e.ExceptionObject}");
        TaskScheduler.UnobservedTaskException += (_, e) =>
        {
            Log.Write($"unobserved task exception: {e.Exception}");
            e.SetObserved();
        };

        fixed (char* name = serviceName)
        {
            var table = stackalloc ServiceTableEntry[2];
            table[0].ServiceName = name;
            table[0].ServiceProc = &ServiceMain;
            table[1].ServiceName = null;
            table[1].ServiceProc = null;

            if (!StartServiceCtrlDispatcher(table))
            {
                int error = Marshal.GetLastWin32Error();
                Console.Error.WriteLine(
                    $"StartServiceCtrlDispatcher failed ({error}). " +
                    "Run this from the service control manager, or use --console.");
                return 1;
            }
        }

        return 0;
    }

    public static void Stop()
    {
        StopRequested.Set();
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvStdcall)])]
    private static void ServiceMain(uint argumentCount, char** arguments)
    {
        try
        {
            _statusHandle = RegisterServiceCtrlHandlerEx(_serviceName, &ControlHandler, nint.Zero);

            if (_statusHandle == nint.Zero)
            {
                return;
            }

            ReportStatus(ServiceStartPending, acceptedControls: 0);

            using var source = new CancellationTokenSource();
            StopRequested.Reset();
            _workerFailed = false;

            var thread = new Thread(() =>
            {
                try
                {
                    _work(source.Token);
                }
                catch (Exception ex)
                {
                    Log.Write($"worker crashed: {ex}");
                }

                // The worker only returns on its own when something went wrong;
                // end the service with an error so the SCM restarts it, instead
                // of leaving a "running" service that indexes nothing.
                if (!source.IsCancellationRequested)
                {
                    _workerFailed = true;
                    StopRequested.Set();
                }
            })
            {
                IsBackground = true,
                Name = "glide-index",
            };

            thread.Start();
            ReportStatus(ServiceRunning, ServiceAcceptStop | ServiceAcceptShutdown);

            StopRequested.Wait();

            ReportStatus(ServiceStopPending, ServiceAcceptStop);
            source.Cancel();
            thread.Join(TimeSpan.FromSeconds(30));

            if (_workerFailed)
            {
                Log.Write("the indexer stopped on its own; reporting a failure so the service is restarted");
            }

            ReportStatus(ServiceStopped, ServiceAcceptStop, _workerFailed ? ErrorServiceSpecificError : 0);
        }
        catch (Exception ex)
        {
            // An exception crossing the unmanaged boundary terminates the process
            // without a useful message.
            Log.Write($"service main failed: {ex}");
            ReportStatus(ServiceStopped, 0, ErrorServiceSpecificError);
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvStdcall)])]
    private static uint ControlHandler(uint control, uint eventType, nint eventData, nint context)
    {
        switch (control)
        {
            case ServiceControlStop:
            case ServiceControlShutdown:
                ReportStatus(ServiceStopPending, ServiceAcceptStop);
                StopRequested.Set();
                return 0;

            default:
                return 0;
        }
    }

    private static void ReportStatus(uint state, uint acceptedControls, uint exitCode = 0)
    {
        if (_statusHandle == nint.Zero)
        {
            return;
        }

        var status = default(ServiceStatus);
        status.ServiceType = ServiceWin32OwnProcess;
        status.CurrentState = state;
        status.ControlsAccepted = acceptedControls;
        status.Win32ExitCode = exitCode;
        status.ServiceSpecificExitCode = exitCode == ErrorServiceSpecificError ? 1u : 0u;
        status.CheckPoint = 0;
        status.WaitHint = 10_000;

        SetServiceStatus(_statusHandle, &status);
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct ServiceTableEntry
    {
        public char* ServiceName;
        public delegate* unmanaged[Stdcall]<uint, char**, void> ServiceProc;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct ServiceStatus
    {
        public uint ServiceType;
        public uint CurrentState;
        public uint ControlsAccepted;
        public uint Win32ExitCode;
        public uint ServiceSpecificExitCode;
        public uint CheckPoint;
        public uint WaitHint;
    }

    [DllImport("advapi32.dll", EntryPoint = "StartServiceCtrlDispatcherW", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool StartServiceCtrlDispatcher(ServiceTableEntry* table);

    [DllImport("advapi32.dll", EntryPoint = "RegisterServiceCtrlHandlerExW", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern nint RegisterServiceCtrlHandlerEx(
        string serviceName,
        delegate* unmanaged[Stdcall]<uint, uint, nint, nint, uint> handler,
        nint context);

    [DllImport("advapi32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetServiceStatus(nint handle, ServiceStatus* status);
}
