using System.Text;
using Glide.Core.Index;

namespace Glide.Parity;

/// <summary>
/// Says how far two indexes of one volume differ. Built a few seconds apart on
/// a disk in use, they never hold quite the same files.
/// </summary>
internal static class IndexDiff
{
    private const double Allowed = 0.01;
    private const int Shown = 5;

    public static int Print(string first, string second)
    {
        HashSet<string> a = Read(first);
        HashSet<string> b = Read(second);
        string[] onlyA = [.. a.Where(entry => !b.Contains(entry))];
        string[] onlyB = [.. b.Where(entry => !a.Contains(entry))];

        Console.WriteLine($"{a.Count} and {b.Count} entries; {onlyA.Length} only in the first, {onlyB.Length} only in the second");
        foreach (string entry in onlyA.Take(Shown).Select(entry => "  < " + entry[1..]).Concat(onlyB.Take(Shown).Select(entry => "  > " + entry[1..])))
        {
            Console.WriteLine(entry);
        }

        return a.Count > 0 && onlyA.Length + onlyB.Length <= a.Count * Allowed ? 0 : 1;
    }

    /// <summary>Every record: its flags as one character, then the path.</summary>
    private static HashSet<string> Read(string path)
    {
        byte[] bytes = File.ReadAllBytes(path);
        var entries = new HashSet<string>();

        for (int at = IndexFile.HeaderSize; at < bytes.Length;)
        {
            int length = bytes.AsSpan(at + 1).IndexOf((byte)0);
            entries.Add((char)('0' + bytes[at]) + Encoding.UTF8.GetString(bytes, at + 1, length));
            at += length + 2;
        }

        return entries;
    }
}
