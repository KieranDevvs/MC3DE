// Prints the decompiled C of every function that references a given data range,
// plus each such function's callers. Used to locate code from a known string or table.
//
// Headless usage (see tools/ghidra/run-headless.ps1):
//   -postScript DecompileRefs.java <startAddr> <length>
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
        String[] args = getScriptArgs();
        Address start = toAddr(Long.decode(args[0]));
        int length = args.length > 1 ? Integer.decode(args[1]) : 1;

        Set<Function> funcs = new LinkedHashSet<>();
        for (int i = 0; i < length; i++) {
            Address a = start.add(i);
            for (Reference r : getReferencesTo(a)) {
                Function f = getFunctionContaining(r.getFromAddress());
                println(String.format("REF %s -> %s in %s", r.getFromAddress(), a,
                        f == null ? "<no function>" : f.getName() + "@" + f.getEntryPoint()));
                if (f != null) funcs.add(f);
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
