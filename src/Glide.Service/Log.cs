using System.Text;

namespace Glide.Service;

/// <summary>
/// Append-only log next to the index files. A service has nowhere to print to,
/// and the event log needs elevation to register a source, so this is the
/// channel an administrator can actually read.
/// </summary>
internal static class Log
{
    private const long MaxBytes = 512 * 1024;

    private static readonly object Gate = new();
    private static readonly string Path = System.IO.Path.Combine(IndexWorker.IndexDirectory, "service.log");

    /// <summary>The log's last non-empty line, or null when there is no log yet.</summary>
    public static string? LastLine()
    {
        lock (Gate)
        {
            try
            {
                if (!File.Exists(Path))
                {
                    return null;
                }

                // The log is capped at half a megabyte; reading the tail is enough.
                using var stream = new FileStream(Path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
                long start = Math.Max(0, stream.Length - 4096);
                stream.Seek(start, SeekOrigin.Begin);
                using var reader = new StreamReader(stream, Encoding.UTF8);
                string tail = reader.ReadToEnd();

                string[] lines = tail.Split('\n', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
                return lines.Length == 0 ? null : lines[^1];
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                return null;
            }
        }
    }

    public static void Write(string message)
    {
        lock (Gate)
        {
            try
            {
                Directory.CreateDirectory(IndexWorker.IndexDirectory);

                var file = new FileInfo(Path);
                if (file.Exists && file.Length > MaxBytes)
                {
                    file.Delete();
                }

                File.AppendAllText(
                    Path,
                    $"{DateTime.Now:yyyy-MM-dd HH:mm:ss} {message}{Environment.NewLine}",
                    Encoding.UTF8);
            }
            catch (IOException)
            {
                // Logging must never take the service down.
            }
            catch (UnauthorizedAccessException)
            {
            }
        }
    }
}
