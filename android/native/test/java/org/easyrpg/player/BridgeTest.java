package org.easyrpg.player;

import static java.nio.charset.StandardCharsets.UTF_8;

import android.content.ContentResolver;
import android.content.Context;
import android.content.res.AssetManager;
import android.graphics.Bitmap;
import android.os.ParcelFileDescriptor;

import org.easyrpg.player.game_browser.Encoding;
import org.easyrpg.player.game_browser.Game;
import org.easyrpg.player.game_browser.GameBrowserHelper;
import org.easyrpg.player.game_browser.GameScanner;
import org.easyrpg.player.player.EasyRpgPlayerActivity;
import org.easyrpg.player.settings.SettingsFontActivity;
import org.easyrpg.player.settings.SettingsGamesFolderActivity;
import org.easyrpg.player.settings.SettingsManager;
import org.libsdl.app.SDL;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.OutputStream;
import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.foreign.ValueLayout;
import java.lang.reflect.Method;
import java.nio.charset.Charset;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.stream.Stream;
import java.util.zip.Deflater;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

import javax.imageio.ImageIO;

/** The app without a window on a PC: the list of games, the settings and the player. See run.sh. */
public class BridgeTest {
    private static final String TREE =
            "content://com.android.externalstorage.documents/tree/primary%3Aeasyrpg";

    private static Path game;
    private static Path easyRpg;
    private static Path games;
    private static EasyRpgPlayerActivity activity;
    private static int failures;

    public static void main(String[] arguments) throws Throwable {
        game = Path.of(arguments[0]);
        Path storage = Path.of(arguments[1]);
        ContentResolver.storage = storage.toFile();
        AssetManager.folder = storage.resolve("assets").toFile();
        Context.files = Files.createDirectories(storage.resolve("config")).toFile();
        easyRpg = Files.createDirectories(storage.resolve("primary/easyrpg"));
        games = easyRpg.resolve("games");
        activity = new EasyRpgPlayerActivity();
        SDL.setContext(activity);
        SettingsManager.init(activity);
        SettingsManager.setEasyRPGFolderURI(android.net.Uri.parse(TREE));
        Helper.createEasyRPGFolders(activity, SettingsManager.getEasyRPGFolderURI(activity));

        System.load(arguments[2]);
        list();
        manyGames();
        rtpAndFonts();
        System.load(arguments[3]);
        System.load(arguments[4]);
        play();
        savedGames(false);
        savedGames(true);
        interruptedWriting(16);
        ContentResolver.failsAfterRename = true;
        savedGames(false);
        interruptedWriting(16);
        ContentResolver.failsAfterRename = false;
        ContentResolver.canRename = false;
        interruptedWriting(32);
        ContentResolver.canRename = true;
        System.out.println(failures == 0 ? "All right" : failures + " failures");
        System.exit(failures);
    }

    private static void check(String what, Object expected, Object actual) {
        if (!expected.equals(actual)) {
            System.out.println("FAILED " + what + "\n  expected " + expected + "\n  but was  " + actual);
            ++failures;
        }
    }

    // The list of games

    private static void list() throws Exception {
        copyGame(games.resolve("Plain"));
        withTitle(games.resolve("한국어 100% +%2F"), "[RPG_RT]\r\nGameTitle=마법사의 탑으로 떠나는 용사의 모험 이야기\r\n", "949");
        withTitle(games.resolve("日本語"), "[RPG_RT]\r\nGameTitle=ゆめにっき\r\n", "932");
        Path hidden = games.resolve(".hidden");
        copyGame(hidden);
        copyGame(games.resolve("Deep/one/two"));
        copyGame(games.resolve("Deep/three"));
        Path missing = games.resolve("Missing files");
        copyGame(missing);
        // The provider lists it, but nobody can open it
        Files.delete(missing.resolve("RPG_RT.ini"));
        Files.createSymbolicLink(missing.resolve("RPG_RT.ini"), Path.of("nowhere"));
        Path damaged = games.resolve("Damaged database");
        copyGame(damaged);
        Files.write(damaged.resolve("RPG_RT.ldb"), new byte[] {3, 'L', 'c', 'f'});
        delete(damaged.resolve("Title"));
        Files.createDirectories(games.resolve("Empty"));
        Path locked = games.resolve("Locked");
        copyGame(locked);
        locked.toFile().setReadable(false, false);
        locked.toFile().setExecutable(false, false);
        Files.createDirectories(games.resolve("Ace/System"));
        Files.createFile(games.resolve("Ace/System/RGSS301.dll"));
        Path picture = games.resolve("Old picture");
        copyGame(picture);
        delete(picture.resolve("Title"));
        Files.createDirectories(picture.resolve("Title"));
        Files.write(picture.resolve("Title/A.XYZ"), xyz(4, 2));

        zip(games.resolve("Archive.zip"), "");
        zip(games.resolve("Two games.zip"), "First/", "More/Second/");
        byte[] archive = Files.readAllBytes(games.resolve("Archive.zip"));
        Files.write(games.resolve("Damaged.zip"), Arrays.copyOf(archive, archive.length / 2));
        Files.write(games.resolve("notes.txt"), "No game".getBytes(UTF_8));
        Files.createDirectories(easyRpg.resolve("../../assets/games"));
        zip(easyRpg.resolve("../../assets/games/Packed.zip"), "");

        ContentResolver.freeBytes = 100;
        check("not packed games", false, scan().containsKey("Packed.zip"));
        check("a full storage", false, Files.exists(games.resolve("Packed.zip.part")));
        ContentResolver.freeBytes = -1;
        SettingsManager.clearGamesCache();
        ContentResolver.failsAfterRename = true;
        Map<String, Game> found = scan();
        ContentResolver.failsAfterRename = false;
        List<String> names = List.of("Ace", "Archive.zip", "First", "Missing files", "Old picture",
                "Packed.zip", "Plain", "Second", "three", "two", "日本語", "한국어 100% +%2F");
        check("games", names, new ArrayList<>(found.keySet()));
        String document = TREE + "/document/primary%3Aeasyrpg%2Fgames/";
        for (String name : List.of("Plain", "한국어 100% +%2F", "Archive.zip")) {
            Game game = found.get(name);
            check("path", document + name, game.getGameFolderPath());
            check("picture", true, game.getTitleScreen() != null);
        }
        check("path", document + "Deep/one/two", found.get("two").getGameFolderPath());
        check("path", document + "Two games.zip/More/Second", found.get("Second").getGameFolderPath());
        check("saves", "", found.get("Plain").getSavePath());
        check("saves", "Archive", found.get("Archive.zip").getSavePath());
        check("saves", "Two games_First", found.get("First").getSavePath());
        check("saves", "Two games_More_Second", found.get("Second").getSavePath());
        check("title", "마법사의 탑으로 떠나는 용사의 모험 이야기", found.get("한국어 100% +%2F").getTitle());
        check("title", "ゆめにっき", found.get("日本語").getTitle());
        check("title", "Missing files", found.get("Missing files").getTitle());
        check("type", "RPG Maker VX Ace", found.get("Ace").getProjectTypeLabel());
        check("type", true, found.get("Ace").isProjectTypeUnsupported());

        Bitmap converted = found.get("Old picture").getTitleScreen();
        var image = ImageIO.read(new java.io.ByteArrayInputStream(converted.file));
        check("size", "4 x 2", image.getWidth() + " x " + image.getHeight());
        check("pixel", "fc030201", Integer.toHexString(image.getRGB(1, 0) & 0xFCFFFFFF));

        Game korean = found.get("한국어 100% +%2F");
        korean.setEncoding(Encoding.JAPANESE);
        check("other encoding", false, korean.getTitle().equals("마법사의 탑으로 떠나는 용사의 모험 이야기"));
        korean.setEncoding(Encoding.KOREAN);
        check("chosen encoding", "마법사의 탑으로 떠나는 용사의 모험 이야기", korean.getTitle());

        // From the cache, and a game that was removed does not come back
        check("cache", names, new ArrayList<>(scan().keySet()));
        Files.delete(games.resolve("Packed.zip"));
        check("removed", false, scan().containsKey("Packed.zip"));
        locked.toFile().setReadable(true);
        locked.toFile().setExecutable(true);

        // An error in the middle of the search: that game is missing, the others are there
        ContentResolver.calls.clear();
        SettingsManager.clearGamesCache();
        int expected = scan().size();
        int calls = ContentResolver.calls.size();
        for (int i = 5; i < calls; i += 7) {
            SettingsManager.clearGamesCache();
            ContentResolver.callsUntilError = i;
            int count = scan().size();
            check("games after an error at " + i, true, count >= expected - 2 && count <= expected);
        }
        ContentResolver.callsUntilError = -1;
    }

    private static void manyGames() throws Exception {
        delete(games);
        Files.createDirectories(games);
        for (int i = 0; i < 300; ++i) {
            Files.createSymbolicLink(games.resolve("Game " + i), game);
        }
        Map<String, Game> found = scan();
        check("many games", 300, found.size());
        // Android can make the screen with the list again while it is searching
        SettingsManager.clearGamesCache();
        List<GameScanner> scanners = Collections.synchronizedList(new ArrayList<>());
        List<Thread> threads = Stream.generate(() -> new Thread(
                () -> scanners.add(GameScanner.getInstance(activity)))).limit(2).toList();
        threads.forEach(Thread::start);
        for (Thread thread : threads) {
            thread.join();
        }
        check("two at once", List.of(300, 300),
                scanners.stream().map(scanner -> scanner.getGameList().size()).toList());
        ContentResolver.calls.clear();
        delete(games);
        copyGame(games.resolve("Plain"));
        for (int i = 0; i < 3000; ++i) {
            Files.createFile(games.resolve("Plain/" + i));
        }
        check("one of many files", 1, scan().size());
        List<String> calls = ContentResolver.calls.stream().filter(call -> call.contains("Plain")).toList();
        System.out.println("The list needs " + calls.size() + " calls for a game: " + calls);
        check("calls", true, calls.size() <= 5);
    }

    private static Map<String, Game> scan() {
        Map<String, Game> found = new TreeMap<>();
        for (Game game : GameScanner.getInstance(activity).getGameList()) {
            found.put(game.getGameFolderName(), game);
        }
        return found;
    }

    // The settings

    private static void rtpAndFonts() throws Exception {
        Path rtp = Files.createDirectories(easyRpg.resolve("rtp/2000/Backdrop"));
        Files.createFile(rtp.resolve("Cave1.PNG"));
        Object result = hitInfo("/2000", 2000);
        check("rtp", "2000", field(result, "version"));
        check("rtp files", "1", field(result, "hits"));
        System.out.println("RTP: " + field(result, "name") + " with 1 of " + field(result, "max"));
        check("no rtp", "0", field(hitInfo("/2003", 2003), "version"));

        Method draw = SettingsFontActivity.class.getDeclaredMethod(
                "DrawText", String.class, int.class, boolean.class);
        draw.setAccessible(true);
        byte[] builtIn = (byte[]) draw.invoke(null, "", 12, true);
        check("font", 304 * 16 * 6 * 4, builtIn.length);
        check("no font", true, Arrays.equals(builtIn, (byte[]) draw.invoke(null, null, 12, true)));
        Files.writeString(Files.createDirectories(easyRpg.resolve("fonts")).resolve("T.bdf"), """
                STARTFONT 2.1
                FONT -test-t-medium-r-normal--12-120-75-75-c-60-iso10646-1
                SIZE 12 75 75
                FONTBOUNDINGBOX 6 12 0 -2
                STARTPROPERTIES 4
                FONT_ASCENT 10
                FONT_DESCENT 2
                CHARSET_REGISTRY "ISO10646"
                CHARSET_ENCODING "1"
                ENDPROPERTIES
                CHARS 1
                STARTCHAR T
                ENCODING 84
                SWIDTH 500 0
                DWIDTH 6 0
                BBX 6 12 0 -2
                BITMAP
                """ + "FC\n".repeat(12) + "ENDCHAR\nENDFONT\n");
        String fonts = SettingsManager.getFontsFolderURI(activity).toString();
        byte[] ofFile = (byte[]) draw.invoke(null, fonts + "%2FT.bdf", 12, true);
        check("font of a file", builtIn.length, ofFile.length);
        check("its letter", false, Arrays.equals(builtIn, ofFile));
        check("missing font", true, draw.invoke(null, fonts + "%2FU.bdf", 12, true) == null);
    }

    private static Object hitInfo(String folder, int version) throws Exception {
        Object info = new SettingsGamesFolderActivity.RtpHitInfo();
        Method detect = SettingsGamesFolderActivity.class.getDeclaredMethod(
                "DetectRtp", String.class, info.getClass(), int.class);
        detect.setAccessible(true);
        String path = SettingsManager.getRTPFolderURI(activity) + folder;
        detect.invoke(new SettingsGamesFolderActivity(), path, info, version);
        return info;
    }

    private static String field(Object object, String name) throws Exception {
        var field = object.getClass().getDeclaredField(name);
        field.setAccessible(true);
        return String.valueOf(field.get(object));
    }

    // The player

    private static void play() throws Throwable {
        zip(games.resolve("ゲーム.zip"), "");
        for (Game game : scan().values()) {
            ContentResolver.calls.clear();
            run(commandLine(game), 2000);
            List<String> calls = ContentResolver.calls;
            System.out.println(game.getGameFolderName() + ": " + calls.size() + " calls");
            for (String call : calls) {
                System.out.println("  " + call);
            }
        }
        String log = Files.readString(easyRpg.resolve("saves/easyrpg-player.log"));
        System.out.println(log);
    }

    private static String[] commandLine(Game game) {
        GameBrowserHelper.launchGame(activity, game, true);
        return (String[]) Context.started.extras.get(EasyRpgPlayerActivity.TAG_COMMAND_LINE);
    }

    /** Recorded keys save the game twice, then it goes on at this place. */
    private static void savedGames(boolean throughPipes) throws Throwable {
        ParcelFileDescriptor.pipes = throughPipes;
        Path keys = easyRpg.resolve("keys");
        Files.writeString(keys, "H EasyRPG Player Recording\nV 2 test\nF 0\n"
                + "F 200,DEBUG_SAVE\nF 202\nF 300,DECISION\nF 302\n"
                + "F 400,DEBUG_SAVE\nF 402\nF 500,DECISION\nF 502\nF 9999\n");
        for (Game game : scan().values()) {
            Path folder = game.getSavePath().isEmpty()
                    ? games.resolve(game.getGameFolderName())
                    : easyRpg.resolve("saves").resolve(game.getSavePath());
            List<String> line = new ArrayList<>(List.of(commandLine(game)));
            List<String> start = List.of("--new-game", "--replay-input", keys.toString());
            Path file = folder.resolve("Save01.lsd");
            Files.deleteIfExists(file);
            ContentResolver.calls.clear();
            run(Stream.concat(line.stream(), start.stream()).toArray(String[]::new), 12_000);
            check("a saved game", true, Files.exists(file));
            String messages = Files.readString(easyRpg.resolve("saves/easyrpg-player.log"));
            check("no warning", false, messages.contains("Failed saving"));
            check("its start", "LcfSaveData", new String(Files.readAllBytes(file), 1, 11, UTF_8));
            long renamed = ContentResolver.calls.stream()
                    .filter(call -> call.contains("Save01.lsd.easyrpg-") && call.startsWith("rename"))
                    .count();
            check("saved twice", 2L, renamed);
            if (throughPipes) {
                byte[] saved = Files.readAllBytes(file);
                ContentResolver.freeBytes = 100;
                run(Stream.concat(line.stream(), start.stream()).toArray(String[]::new), 12_000);
                ContentResolver.freeBytes = -1;
                check("old in a full storage", true, Arrays.equals(saved, Files.readAllBytes(file)));
            }
            try (Stream<Path> files = Files.list(folder)) {
                check("no other files", 0L,
                        files.filter(path -> path.toString().contains(".easyrpg-")).count());
            }
            System.out.println(String.join("\n  ", ContentResolver.calls));

            line.addAll(List.of("--load-game-id", "1"));
            Path log = easyRpg.resolve("saves/easyrpg-player.log");
            Files.delete(log);
            run(line.toArray(String[]::new), 3000);
            String text = Files.readString(log);
            System.out.println(text);
            check("no error", false, text.contains("Error"));
        }
        ParcelFileDescriptor.pipes = false;
    }

    /**
     * A large log file is cut at the start. After every possible end or error it is there, old
     * or new.
     */
    private static void interruptedWriting(int ends) throws Throwable {
        for (boolean isLast : new boolean[] {true, false}) {
            interruptedWriting(ends, isLast);
        }
    }

    private static void interruptedWriting(int ends, boolean isLast) throws Throwable {
        Path saves = easyRpg.resolve("saves");
        String folder = TREE + "/document/primary%3Aeasyrpg%2Fsaves";
        String project = TREE + "/document/primary%3Aeasyrpg%2Fgames/Plain";
        String[] line = {"--project-path", project, "--log-file", folder + "/log"};
        String[] lineWithSaves = {"--project-path", project, "--save-path", folder};
        String old = "An old line\n".repeat(100_000);
        List<Integer> sizes = new ArrayList<>();
        for (int calls = 0; calls < ends; ++calls) {
            Files.writeString(saves.resolve("log"), old);
            ContentResolver.isLast = isLast;
            ContentResolver.callsUntilError = calls;
            run(line, 400);
            ContentResolver.callsUntilError = -1;
            run(lineWithSaves, 400);
            String log = Files.readString(saves.resolve("log"));
            check("an old line first after " + calls, true, log.startsWith("An old line\nAn old"));
            check("nothing is missing", true, log.length() >= (1 << 20) - 12);
            sizes.add(log.length());
            try (Stream<Path> files = Files.list(saves)) {
                check("no other files", List.of("log"), files.map(Path::getFileName)
                        .map(Path::toString).filter(name -> name.startsWith("log")).toList());
            }
        }
        String event = isLast ? "end" : "error";
        System.out.println("Log with an " + event + " after 0, 1, ... calls: " + sizes);
    }

    /** SDL calls this function in a thread of its own. */
    private static void run(String[] arguments, int milliseconds) throws Throwable {
        Method endGame = EasyRpgPlayerActivity.class.getMethod("endGame");
        Thread end = new Thread(() -> {
            try {
                Thread.sleep(milliseconds);
                endGame.invoke(null);
            } catch (ReflectiveOperationException | InterruptedException e) {
                throw new AssertionError(e);
            }
        });
        end.start();
        List<String> line = new ArrayList<>(List.of("app"));
        Collections.addAll(line, arguments);
        FunctionDescriptor type = FunctionDescriptor.of(
                ValueLayout.JAVA_INT, ValueLayout.JAVA_INT, ValueLayout.ADDRESS);
        MemorySegment main = SymbolLookup.loaderLookup().find("SDL_main").orElseThrow();
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment pointers = arena.allocateArray(ValueLayout.ADDRESS, line.size() + 1);
            for (int i = 0; i < line.size(); ++i) {
                pointers.setAtIndex(ValueLayout.ADDRESS, i, arena.allocateUtf8String(line.get(i)));
            }
            int result = (int) Linker.nativeLinker().downcallHandle(main, type)
                    .invokeExact(line.size(), pointers);
            check("end of the player", 0, result);
        }
        end.join();
    }

    // Files

    private static void copyGame(Path target) throws IOException {
        try (Stream<Path> files = Files.walk(game)) {
            for (Path file : (Iterable<Path>) files::iterator) {
                Path copy = target.resolve(game.relativize(file).toString());
                Files.createDirectories(copy.getParent());
                Files.copy(file, copy);
            }
        }
    }

    private static void withTitle(Path target, String ini, String encoding) throws IOException {
        copyGame(target);
        Charset charset = Charset.forName(encoding.equals("932") ? "windows-31j" : "x-windows-949");
        Files.write(target.resolve("RPG_RT.ini"), ini.getBytes(charset));
    }

    private static void zip(Path target, String... folders) throws IOException {
        try (OutputStream file = Files.newOutputStream(target);
             ZipOutputStream zip = new ZipOutputStream(file);
             Stream<Path> files = Files.walk(game)) {
            for (Path entry : (Iterable<Path>) files.filter(Files::isRegularFile)::iterator) {
                for (String folder : folders) {
                    zip.putNextEntry(new ZipEntry(folder + game.relativize(entry)));
                    Files.copy(entry, zip);
                }
            }
        }
    }

    private static byte[] xyz(int width, int height) {
        byte[] content = new byte[3 * 256 + width * height];
        for (int i = 0; i < content.length; ++i) {
            content[i] = (byte) (i < 768 ? i : i - 768);
        }
        content[3] = 3;
        content[4] = 2;
        content[5] = 1;
        Deflater deflater = new Deflater();
        deflater.setInput(content);
        deflater.finish();
        byte[] compressed = new byte[2000];
        int size = deflater.deflate(compressed);
        ByteArrayOutputStream file = new ByteArrayOutputStream();
        file.writeBytes("XYZ1".getBytes(UTF_8));
        file.writeBytes(new byte[] {(byte) width, 0, (byte) height, 0});
        file.write(compressed, 0, size);
        return file.toByteArray();
    }

    private static void delete(Path path) throws IOException {
        try (Stream<Path> files = Files.walk(path)) {
            for (Path file : files.sorted(Collections.reverseOrder()).toList()) {
                Files.delete(file);
            }
        }
    }
}
