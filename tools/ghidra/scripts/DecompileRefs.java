// Prints the decompiled C of every function that references a given data range,
// plus each such function's callers. Used to locate code from a known string or table.
//
// Headless usage (see tools/ghidra/run-headless.ps1):
//   -postScript DecompileRefs.java <startAddr> <length> [<startAddr> <length> ...]
//@category MC3DE

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.Reference;

import java.util.LinkedHashSet;
import java.util.Set;

public class DecompileRefs extends GhidraScript {
    @Override
    protected void run() throws Exception {
        // Arguments: pairs of <startAddr> <length>, e.g. 0x619F88 48 0x647D30 32
        String[] args = getScriptArgs();
        Set<Function> funcs = new LinkedHashSet<>();
        for (int p = 0; p < args.length; p += 2) {
            Address start = toAddr(Long.decode(args[p]));
            int length = p + 1 < args.length ? Integer.decode(args[p + 1]) : 1;
            for (int i = 0; i < length; i++) {
                Address a = start.add(i);
                for (Reference r : getReferencesTo(a)) {
                    Function f = getFunctionContaining(r.getFromAddress());
                    println(String.format("REF %s -> %s in %s", r.getFromAddress(), a,
                            f == null ? "<no function>" : f.getName() + "@" + f.getEntryPoint()));
                    if (f != null) funcs.add(f);
                }
            }
        }

        DecompInterface dec = new DecompInterface();
        dec.openProgram(currentProgram);
        for (Function f : funcs) {
            println("==== FUNCTION " + f.getName() + " @ " + f.getEntryPoint());
            for (Function c : f.getCallingFunctions(monitor)) {
                println("  CALLER " + c.getName() + " @ " + c.getEntryPoint());
            }
            DecompileResults res = dec.decompileFunction(f, 120, monitor);
            println(res.decompileCompleted() ? res.getDecompiledFunction().getC() : "<decompile failed: " + res.getErrorMessage() + ">");
        }
        dec.dispose();
    }
}
