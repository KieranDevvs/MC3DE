// Decompiles every function of the program, one file per function, and writes the call graph beside them. Code that
// auto-analysis missed is found first (in memory only): call targets, code pointers held in data (vtables,
// callback tables), addresses built in code, and code left between functions.
//
// Headless usage (see tools/ghidra/run-headless.ps1):
//   -postScript DecompileAll.java <output folder> <code start> <code end> [<start> <end> ...]
// Output: <entry>.c per function, functions.tsv (entry, size, instructions, how it was found, body hash, name),
//   calls.tsv (caller, callee), refs.tsv (function, kind, address holding or taking its pointer), strings.tsv.
//@category MC3DE

import ghidra.app.decompiler.DecompInterface;
import ghidra.app.decompiler.DecompileResults;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.*;
import ghidra.program.model.listing.*;
import ghidra.program.model.mem.*;
import ghidra.program.model.symbol.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicInteger;

public class DecompileAll extends GhidraScript {
    private final Map<Long, String> found = new HashMap<>();

    private static boolean in(long[] code, long a) {
        for (int i = 0; i + 1 < code.length; i += 2) if (a >= code[i] && a < code[i + 1]) return true;
        return false;
    }

    // The next code word after a, across the gaps between regions.
    private static long next(long[] code, long a) {
        a += 4;
        for (int i = 0; i + 1 < code.length; i += 2) if (a < code[i + 1]) return Math.max(a, code[i]);
        return code[code.length - 1];
    }

    private int word(long a) {
        try { return currentProgram.getMemory().getInt(toAddr(a)); } catch (MemoryAccessException e) { return 0; }
    }

    private boolean make(long a, String how) throws Exception {
        Address at = toAddr(a);
        if (getFunctionAt(at) != null) return false;
        if (getInstructionAt(at) == null) {
            if (getInstructionContaining(at) != null) return false;
            clearListing(at);
            disassemble(at);
        }
        if (getInstructionAt(at) == null || createFunction(at, null) == null) return false;
        found.put(a, how);
        return true;
    }

    // An entry follows a return (or a tail jump) with its delay slot, allowing alignment padding.
    private boolean afterReturn(long a, long start) {
        long p = a - 4;
        while (p > start && word(p) == 0) p -= 4;
        for (long q = p; q >= p - 4 && q >= start; q -= 4) {
            int w = word(q);
            if (w == 0x03E00008 || (w >>> 26) == 2 || (w >>> 16) == 0x1000) return true;
            if ((w & 0xFC1FFFFF) == 0x00000008) return true;
        }
        return word(a - 4) == 0 && word(p) == 0x03E00008;
    }

    @Override
    protected void run() throws Exception {
        String[] args = getScriptArgs();
        File out = new File(args[0]);
        out.mkdirs();
        long[] code = new long[args.length - 1];
        for (int i = 0; i < code.length; i++) code[i] = Long.decode(args[i + 1]);
        long start = code[0], end = code[code.length - 1];
        // The loaded image; the blocks after it are BSS and read as zero.
        long dataEnd = currentProgram.getMemory().getBlock(toAddr(start)).getEnd().getOffset();
        for (int pass = 0; pass < 4; pass++) {
            int n = 0;
            for (long a = next(code, start - 4); a < end; a = next(code, a)) {
                int w = word(a);
                if ((w >>> 26) != 3) continue;
                long t = (w & 0x3FFFFFFL) << 2;
                if (in(code, t) && getInstructionAt(toAddr(a)) != null && make(t, "call")) n++;
            }
            for (long a = start; a < dataEnd - 3; a += 4) {
                if (in(code, a)) continue;
                long t = word(a) & 0xFFFFFFFFL;
                if (!in(code, t) || (t & 3) != 0) continue;
                if (getFunctionAt(toAddr(t)) == null && afterReturn(t, start) && make(t, "pointer")) n++;
            }
            for (long a = next(code, start - 4); a < end; a = next(code, a)) {
                if (getInstructionAt(toAddr(a)) != null || word(a) == 0 || !afterReturn(a, start)) continue;
                if (getDataContaining(toAddr(a)) != null && getDataContaining(toAddr(a)).isDefined()) continue;
                if (make(a, "gap")) n++;
            }
            println("DecompileAll: pass " + pass + " added " + n);
            if (n == 0) break;
        }

        List<Function> all = new ArrayList<>();
        for (Function f : currentProgram.getFunctionManager().getFunctions(true)) {
            long e = f.getEntryPoint().getOffset();
            if (in(code, e)) all.add(f);
        }
        Listing listing = currentProgram.getListing();
        ReferenceManager rm = currentProgram.getReferenceManager();
        try (PrintWriter fn = w(out, "functions.tsv"); PrintWriter calls = w(out, "calls.tsv");
             PrintWriter refs = w(out, "refs.tsv"); PrintWriter strs = w(out, "strings.tsv")) {
            for (Function f : all) {
                long e = f.getEntryPoint().getOffset();
                int n = 0, h = 17;
                Set<Long> seen = new TreeSet<>();
                for (Instruction i : listing.getInstructions(f.getBody(), true)) {
                    n++;
                    int iw = word(i.getAddress().getOffset());
                    int op = iw >>> 26;
                    h = h * 31 + (op == 2 || op == 3 ? op : op == 0 ? iw : iw >>> 16);
                    if (op == 3 || op == 2) {
                        long t = (iw & 0x3FFFFFFL) << 2;
                        if (op == 3 || getFunctionAt(toAddr(t)) != null) seen.add(t);
                    }
                    for (Reference r : i.getReferencesFrom()) {
                        Data d = listing.getDefinedDataAt(r.getToAddress());
                        if (d != null && d.hasStringValue())
                            strs.printf("%08x\t%s%n", e, String.valueOf(d.getValue()).replaceAll("[\\t\\r\\n]", " "));
                    }
                }
                for (long t : seen) calls.printf("%08x\t%08x%n", e, t);
                for (Reference r : rm.getReferencesTo(f.getEntryPoint())) {
                    if (r.getReferenceType().isCall() || r.getReferenceType().isJump()) continue;
                    refs.printf("%08x\tcode\t%s%n", e, r.getFromAddress());
                }
                fn.printf("%08x\t%d\t%d\t%s\t%08x\t%s%n", e, f.getBody().getNumAddresses(), n,
                    found.getOrDefault(e, "analysis"), h, f.getName());
            }
            for (long a = start; a < dataEnd - 3; a += 4) {
                if (in(code, a)) continue;
                long t = word(a) & 0xFFFFFFFFL;
                if (in(code, t) && getFunctionAt(toAddr(t)) != null) refs.printf("%08x\tdata\t%08x%n", t, a);
            }
        }
        // Report code that is still in no function.
        long loose = 0;
        try (PrintWriter gaps = w(out, "gaps.tsv")) {
            long from = -1;
            for (long a = start; a <= end; a += 4) {
                boolean g = in(code, a) && word(a) != 0 && getFunctionContaining(toAddr(a)) == null;
                if (g) loose++;
                if (g && from < 0) from = a;
                if (!g && from >= 0) { gaps.printf("%08x\t%08x%n", from, a); from = -1; }
            }
        }
        println("DecompileAll: " + all.size() + " functions, " + loose + " words outside them");

        int threads = Math.max(1, Runtime.getRuntime().availableProcessors() - 2);
        ConcurrentLinkedQueue<Function> queue = new ConcurrentLinkedQueue<>(all);
        AtomicInteger done = new AtomicInteger(), failed = new AtomicInteger();
        ExecutorService pool = Executors.newFixedThreadPool(threads);
        for (int t = 0; t < threads; t++) pool.submit(() -> {
            DecompInterface dec = new DecompInterface();
            dec.openProgram(currentProgram);
            for (Function f; (f = queue.poll()) != null; ) {
                String c;
                try {
                    DecompileResults res = dec.decompileFunction(f, 120, monitor);
                    if (res.decompileCompleted()) c = res.getDecompiledFunction().getC();
                    else { c = "<decompile failed: " + res.getErrorMessage() + ">"; failed.incrementAndGet(); }
                    try (Writer o = new OutputStreamWriter(new FileOutputStream(new File(out,
                            String.format("%08x.c", f.getEntryPoint().getOffset()))), StandardCharsets.UTF_8)) { o.write(c); }
                } catch (Exception x) { failed.incrementAndGet(); }
                int n = done.incrementAndGet();
                if (n % 500 == 0) println("DecompileAll: decompiled " + n + "/" + all.size());
            }
            dec.dispose();
        });
        pool.shutdown();
        pool.awaitTermination(3, TimeUnit.HOURS);
        println("DecompileAll: finished " + done.get() + ", failed " + failed.get());
    }

    private PrintWriter w(File dir, String name) throws IOException {
        return new PrintWriter(new OutputStreamWriter(new FileOutputStream(new File(dir, name)), StandardCharsets.UTF_8));
    }
}
