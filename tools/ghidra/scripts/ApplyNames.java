// Applies names (and comments) from docs/engine/symbols.csv to the program: functions are renamed,
// other addresses get a label.
//
// Headless usage: tools/ghidra/apply-names.ps1
//@category MC3DE

import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.CodeUnit;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

public class ApplyNames extends GhidraScript {
    @Override
    protected void run() throws Exception {
        List<String> lines = Files.readAllLines(Path.of(getScriptArgs()[0]));
        int named = 0;
        for (String line : lines.subList(1, lines.size())) {
            String[] f = line.split(",", 3);
            if (f.length < 2 || f[1].isBlank()) continue;
            Address a = toAddr(Long.decode(f[0].trim()));
            Function fn = getFunctionAt(a);
            if (fn == null) fn = createFunction(a, null);
            if (fn != null) fn.setName(f[1].trim(), SourceType.USER_DEFINED);
            else createLabel(a, f[1].trim(), true, SourceType.USER_DEFINED);
            if (f.length > 2 && !f[2].isBlank()) currentProgram.getListing().setComment(a, CodeUnit.PLATE_COMMENT, f[2].trim());
            named++;
        }
        println("ApplyNames: " + named + " names applied");
    }
}
