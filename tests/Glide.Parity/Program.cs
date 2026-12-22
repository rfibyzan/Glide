using Glide.Parity;

// What the Rust port is checked against. "generate" writes the letter tables
// and the shared cases into the repository; "dump" prints ranked rows from real
// index files, for a comparison that stays on the machine it runs on.
switch (args)
{
    case ["generate", string root]:
        LetterTables.Write(Path.Combine(root, "rust", "crates", "glide-core", "src", "text_tables.rs"));
        SharedCases.Write(Path.Combine(root, "rust", "parity"));
        return 0;

    case ["dump", string indexFolder, string queryFile, string output]:
        RealIndexDump.Write(indexFolder, queryFile, output);
        return 0;

    default:
        Console.Error.WriteLine("Glide.Parity generate <repository root>");
        Console.Error.WriteLine("Glide.Parity dump <index folder> <query file> <output file>");
        return 2;
}
