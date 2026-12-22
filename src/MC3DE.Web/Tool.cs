using System.Reflection;
using System.Runtime.InteropServices.JavaScript;
using System.Runtime.Versioning;

namespace MC3DE.Web;

/// <summary>
/// The page's way to the disc tool (PC-09): one command, run to its end before the call returns, because the engine waits
/// for the file it opened.
/// </summary>
[SupportedOSPlatform("browser")]
public static partial class Tool
{
    [JSExport]
    public static int Run(string[] args) => (int)Assembly.GetExecutingAssembly().EntryPoint!.Invoke(null, BindingFlags.DoNotWrapExceptions, null, [args], null)!;

    /// <summary>Lets go of the last command's memory; a runtime in the browser has at most 2 GB.</summary>
    [JSExport]
    public static void Tidy() => GC.Collect(GC.MaxGeneration, GCCollectionMode.Aggressive, blocking: true, compacting: true);
}
