// Prints the instruction listing of the functions at the given addresses (Ghidra's own decoding, which handles the
// R5900 instructions a plain objdump listing misses, e.g. the unaligned ldl / ldr / sdl / sdr).
//
// Headless usage (see tools/ghidra/run-headless.ps1):
//   -postScript ListingAt.java <addr> [<addr> ...]
//@category MC3DE

import ghidra.app.script.GhidraScript;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Instruction;
import ghidra.program.model.listing.InstructionIterator;

public class ListingAt extends GhidraScript {
    @Override
    protected void run() throws Exception {
        for (String a : getScriptArgs()) {
            Function f = getFunctionContaining(toAddr(Long.decode(a)));
            if (f == null) f = createFunction(toAddr(Long.decode(a)), null);
            if (f == null) { println("NO FUNCTION AT " + a); continue; }
            println("==== LISTING " + f.getName() + " @ " + f.getEntryPoint());
            InstructionIterator it = currentProgram.getListing().getInstructions(f.getBody(), true);
            StringBuilder sb = new StringBuilder();
            while (it.hasNext()) {
                Instruction ins = it.next();
                sb.append(ins.getAddress()).append(": ").append(ins.toString()).append('\n');
            }
            println(sb.toString());
        }
    }
}
