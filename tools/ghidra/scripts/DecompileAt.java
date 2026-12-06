// Prints the decompiled C of functions at the given addresses, optionally following callees.
//
// Headless usage (see tools/ghidra/run-headless.ps1):
//   -postScript DecompileAt.java [depth N] <addr> [<addr> ...]
// depth=1 also decompiles every function the listed ones call directly, and so on.
//@category MC3DE

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.listing.Function;

import java.util.ArrayDeque;
import java.util.Deque;
import java.util.LinkedHashSet;
import java.util.Set;

public class DecompileAt extends GhidraScript {
    @Override
    protected void run() throws Exception {
        int depth = 0;
        Deque<Object[]> queue = new ArrayDeque<>();
        String[] args = getScriptArgs();
        for (int i = 0; i < args.length; i++) {
            String a = args[i];
            // Ghidra splits "depth=N" into "depth" "N"; accept both forms.
            if (a.startsWith("depth=")) { depth = Integer.parseInt(a.substring(6)); continue; }
            if (a.equals("depth")) { depth = Integer.parseInt(args[++i]); continue; }
            Function f = getFunctionContaining(toAddr(Long.decode(a)));
            // Not defined by the analysis (e.g. reached only through a vtable): define it for this run (the project
            // opens read-only, so nothing is saved).
            if (f == null) f = createFunction(toAddr(Long.decode(a)), null);
            if (f == null) { println("NO FUNCTION AT " + a); continue; }
            queue.add(new Object[] { f, 0 });
        }

        Set<Function> seen = new LinkedHashSet<>();
        DecompInterface dec = new DecompInterface();
        dec.openProgram(currentProgram);
        while (!queue.isEmpty()) {
            Object[] item = queue.poll();
            Function f = (Function) item[0];
            int level = (Integer) item[1];
            if (!seen.add(f)) continue;

            println("==== FUNCTION " + f.getName() + " @ " + f.getEntryPoint() + " (depth " + level + ")");
            DecompileResults res = dec.decompileFunction(f, 120, monitor);
            println(res.decompileCompleted() ? res.getDecompiledFunction().getC() : "<decompile failed: " + res.getErrorMessage() + ">");
            if (level < depth) {
                for (Function c : f.getCalledFunctions(monitor)) queue.add(new Object[] { c, level + 1 });
            }
        }
        dec.dispose();
    }
}
