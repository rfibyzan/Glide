using Glide.Parity;

// What the Rust port is checked against. "generate" writes the letter tables
// and the shared cases into the repository. The others work on real files, for
// comparisons that stay on the machine they run on: "dump" prints ranked rows,
// "capture" saves a volume's journal records, "build" makes an index of them
// and "diff" compares two indexes.
switch (args)
{
    case ["generate", string root]:
        LetterTables.Write(Path.Combine(root, "rust", "crates", "glide-core", "src", "text_tables.rs"));
        SharedCases.Write(Path.Combine(root, "rust", "parity"));
        ServiceCases.Write(Path.Combine(root, "rust", "parity", "service"));
        LauncherCases.Write(Path.Combine(root, "rust", "parity", "launcher.json"));
        return 0;

    case ["dump", string indexFolder, string queryFile, string output]:
        RealIndexDump.Write(indexFolder, queryFile, output);
        return 0;

    case ["capture", string volume, string records]:
        RecordFile.Capture(volume, records);
        return 0;

    case ["build", string records, string root, string quietFolder, string index]:
        RecordFile.Build(records, root, quietFolder, index);
        return 0;

    case ["diff", string first, string second]:
        return IndexDiff.Print(first, second);

    default:
        Console.Error.WriteLine("Glide.Parity generate <repository root>");
        Console.Error.WriteLine("Glide.Parity dump <index folder> <query file> <output file>");
        Console.Error.WriteLine("Glide.Parity capture <drive letter> <record file>");
        Console.Error.WriteLine("Glide.Parity build <record file> <volume root> <quiet folder> <index file>");
        Console.Error.WriteLine("Glide.Parity diff <index file> <index file>");
        return 2;
}
