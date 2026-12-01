// Prints the decompiled C of every function whose entry point lies in [start, end). Addresses that are
// listed after the range (optional) are first turned into functions (in memory only), for code Ghidra's
// auto-analysis missed.
//
// Headless usage (see tools/ghidra/run-headless.ps1):
//   -postScript DecompileRange.java <start> <end> [<extra function entry> ...]
//@category MC3DE

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.FunctionIterator;

public class DecompileRange extends GhidraScript {
    @Override
    protected void run() throws Exception {
        String[] args = getScriptArgs();
        Address start = toAddr(Long.decode(args[0]));
        Address end = toAddr(Long.decode(args[1]));
        for (int i = 2; i < args.length; i++) {
            Address a = toAddr(Long.decode(args[i]));
            if (getFunctionAt(a) == null) {
                disassemble(a);
                createFunction(a, null);
            }
        }
        DecompInterface dec = new DecompInterface();
        dec.openProgram(currentProgram);
        FunctionIterator it = currentProgram.getFunctionManager().getFunctions(new AddressSet(start, end.subtract(1)), true);
        while (it.hasNext()) {
            Function f = it.next();
            println("==== FUNCTION " + f.getName() + " @ " + f.getEntryPoint());
            DecompileResults res = dec.decompileFunction(f, 120, monitor);
            println(res.decompileCompleted() ? res.getDecompiledFunction().getC() : "<decompile failed: " + res.getErrorMessage() + ">");
        }
        dec.dispose();
    }
}
