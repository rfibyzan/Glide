using System.Buffers.Binary;
using System.Text;
using Glide.Core.Index;
using Glide.Core.Index.Usn;

namespace Glide.Parity;

/// <summary>
/// Journal records in a file, so both index builders can read the same ones:
/// blocks of USN_RECORD_V2, as the volume hands them over, each after its
/// length as a 32-bit number.
/// </summary>
internal static class RecordFile
{
    private const int BlockSize = 1 << 20;

    public static byte[] Record(ulong fileId, ulong parentId, ReadOnlySpan<byte> nameUtf16, uint attributes = 0)
    {
        byte[] record = new byte[(UsnRecordParser.V2HeaderSize + nameUtf16.Length + 7) & ~7];

        BinaryPrimitives.WriteInt32LittleEndian(record, record.Length);
        BinaryPrimitives.WriteUInt16LittleEndian(record.AsSpan(4), UsnRecordParser.V2MajorVersion);
        BinaryPrimitives.WriteUInt64LittleEndian(record.AsSpan(8), fileId);
        BinaryPrimitives.WriteUInt64LittleEndian(record.AsSpan(16), parentId);
        BinaryPrimitives.WriteUInt32LittleEndian(record.AsSpan(52), attributes);
        BinaryPrimitives.WriteUInt16LittleEndian(record.AsSpan(56), (ushort)nameUtf16.Length);
        BinaryPrimitives.WriteUInt16LittleEndian(record.AsSpan(58), UsnRecordParser.V2HeaderSize);
        nameUtf16.CopyTo(record.AsSpan(UsnRecordParser.V2HeaderSize));

        return record;
    }

    public static byte[] Record(ulong fileId, ulong parentId, string name, uint attributes = 0) =>
        Record(fileId, parentId, Encoding.Unicode.GetBytes(name), attributes);

    /// <summary>Every record of a volume. Needs administrator rights.</summary>
    public static void Capture(string volume, string path)
    {
        using UsnVolume usn = UsnVolume.Open(volume);
        using var writer = new Writer(path, BlockSize);
        long count = usn.Enumerate(new byte[UsnVolume.EnumerateBufferBytes], (in UsnRecordView record) =>
            writer.Add(Record(record.FileId, record.ParentId, record.NameUtf16, record.Attributes)));
        Console.WriteLine($"{count} records");
    }

    public static long Read(string path, UsnRecordVisitor visitor)
    {
        using var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read, bufferSize: 1);
        byte[] length = new byte[4];
        byte[] block = [];
        long count = 0;

        while (stream.ReadAtLeast(length, 4, throwOnEndOfStream: false) == 4)
        {
            int size = BinaryPrimitives.ReadInt32LittleEndian(length);
            if (size > block.Length)
            {
                block = new byte[size];
            }

            stream.ReadExactly(block, 0, size);
            int offset = 0;

            while (UsnRecordParser.TryReadView(block.AsSpan(0, size), ref offset, out UsnRecordView record))
            {
                visitor(record);
                count++;
            }
        }

        return count;
    }

    public static void Build(string records, string root, string quietFolder, string index)
    {
        var clock = System.Diagnostics.Stopwatch.StartNew();
        var (written, enumerated, resolved, quiet) =
            IndexBuilder.Write((_, visitor) => Read(records, visitor), root, index, skip: null, onEnumerated: null, quietFolder);

        Console.WriteLine($"{written} entries ({enumerated} records, {resolved} directories, {quiet.Count} quiet) in {clock.ElapsedMilliseconds} ms");
    }

    internal sealed class Writer(string path, int blockSize) : IDisposable
    {
        private readonly FileStream _stream = new(path, FileMode.Create);
        private readonly MemoryStream _block = new();

        public void Add(byte[] record)
        {
            if (_block.Length > 0 && _block.Length + record.Length > blockSize)
            {
                Flush();
            }

            _block.Write(record);
        }

        public void Dispose()
        {
            Flush();
            _stream.Dispose();
        }

        private void Flush()
        {
            byte[] length = new byte[4];
            BinaryPrimitives.WriteInt32LittleEndian(length, (int)_block.Length);
            _stream.Write(length);
            _stream.Write(_block.GetBuffer(), 0, (int)_block.Length);
            _block.SetLength(0);
        }
    }
}
