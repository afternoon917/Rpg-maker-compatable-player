"""Compares the detection of encodings with the original: names, confidences and order of ICU's
charset detector for texts in many languages and encodings, whole, cut, repeated and damaged,
and what liblcf makes of them, also for databases."""
import random
import re
import sys
from pathlib import Path

from checklib import Check

LATIN = ["cp1252", "latin-1", "cp850", "mac-roman"]
CENTRAL = ["cp1250", "iso8859-2", "cp852"]
CYRILLIC = ["cp1251", "koi8-r", "iso8859-5", "cp866"]
JAPANESE = ["cp932", "euc-jp", "iso2022-jp", "euc-jis-2004"]
CHINESE = ["gb18030", "cp936", "hz", "cp950", "big5hkscs"]
UNICODE = ["utf-8", "utf-8-sig", "utf-16", "utf-16-le", "utf-16-be", "utf-32", "utf-32-le", "utf-32-be", "utf-7"]
# Words of a menu and names of files, then sentences of a game
TEXTS = [
    (["ascii", "cp037", "cp500"], "Save|Quit|New Game|Load|Exit|Status|Row|Order|Wait|Level|HP|MP|Normal|Attack|Defense|Mind|Agility|Weapon|Shield|Armor|Helmet|Accessory|File|Yes|No|title1|Vehicles|Game Over|System",
     "The old man in the tower told us that nobody has opened this door for a hundred years. If you want to go there, take the lantern and don't look back! It's dangerous, and the monsters are stronger than they seem."),
    (LATIN, "Speichern|Beenden|Neues Spiel|Spiel laden|Zurück|Stärke|Rüstung|Zubehör|Fähigkeiten|Gegenstände|Ausrüstung|Übersicht",
     "Der König wartet schon seit Tagen auf dich. Geh über die Brücke und dann nach Süden, aber sei vorsichtig: im Wald gibt es Wölfe und noch größere Gefahren. Möchtest du die Prüfung jetzt beginnen?"),
    (LATIN, "Sauvegarder|Quitter|Nouvelle partie|Charger|Défense|Équipement|Compétences|Arrêter|Où est-ce ?|Très bien",
     "Le château a été détruit pendant la guerre, et depuis personne n'est revenu dans cette région. Là-bas, tu trouveras peut-être une épée très ancienne. Ça ne sera pas facile, mais nous n'avons pas le choix."),
    (LATIN, "Guardar|Salir|Nueva partida|Cargar|Daño|Armadura|Escudo|Agilidad|Sí|No|Opción|¿Seguro?|¡Adiós!",
     "¿Quién eres tú? Nunca había visto a un extranjero en esta aldea. El camino que va a la montaña está cerrado desde el año pasado, pero mi señor puede enseñarte otra ruta. ¡Date prisa, que los demás ya se han ido!"),
    (LATIN, "Salva|Esci|Nuova partita|Carica|Difesa|Agilità|Abilità|Scudo|Elmo|Sì|No",
     "La città è stata abbandonata molto tempo fa, perché nella torre viveva un drago. Nessuno sa che cosa sia successo della principessa, ma si dice che sia ancora lì. Vuoi andare a vedere?"),
    (LATIN, "Salvar|Sair|Novo jogo|Carregar|Condição|Força|Proteção|Não|Sim|Coração",
     "Você não devia estar aqui, esta região é muito perigosa. Há três dias que os soldados procuram uma pessoa com a sua descrição. Então, se quiser fugir, é melhor sair da cidade antes do amanhecer."),
    (LATIN, "Opslaan|Stoppen|Nieuw spel|Laden|Verdediging|Uitrusting|Ja|Nee",
     "Het is al laat en de poort van de stad wordt zo gesloten. Ga naar de herberg en vraag of er nog een kamer vrij is, dan kunnen we morgen verder praten over wat er met de ring gebeurd is."),
    (LATIN, "Spara|Avsluta|Nytt spel|Ladda|Försvar|Sköld|Hjälm|Föremål|Nej|På|Från",
     "Det är inte så långt till sjön, men vägen går genom skogen och där får man inte gå ensam. När jag var ung såg jag något stort mellan träden. Vill du att jag följer med dig?"),
    (LATIN, "Gem|Afslut|Nyt spil|Indlæs|Forsvar|Rustning|Hjælm|Ændre|Nej|Ødelæg|På",
     "Der er ikke nogen på øen, som har set skibet siden i går. Men hvis du går op på bakken, kan du måske få øje på det. Pas på, for det blæser meget, og det er ved at blive mørkt."),
    (LATIN, "Lagre|Avslutt|Nytt spill|Last inn|Forsvar|Hjelm|Gjenstander|Nei|Åpne|Lås",
     "Jeg har ikke sett broren min på tre år, men jeg tror at han fortsatt er i live. Han dro til fjells for å finne sverdet, og ingen har hørt noe fra ham etter det. Kan du hjelpe meg?"),
    (CENTRAL, "Uložit|Konec|Nová hra|Načíst|Štít|Brnění|Útok|Obrana|Předměty|Ano|Ne|Zpět",
     "Před dlouhými lety žil v tomto hradě král, který měl tři dcery. Dnes už sem nikdo nechodí, protože se říká, že tu straší. Jestli chceš jít dovnitř, vezmi si s sebou světlo a buď opatrný."),
    (CENTRAL, "Mentés|Kilépés|Új játék|Betöltés|Védelem|Páncél|Sisak|Tárgyak|Igen|Nem|Erő",
     "Az öreg halász azt mondta, hogy a hajó nem indul el, amíg a vihar el nem vonul. Menj vissza a fogadóba, és kérdezd meg, van-e még szabad szoba. Holnap reggel majd megbeszéljük, mit tegyünk."),
    (CENTRAL, "Zapisz|Wyjście|Nowa gra|Wczytaj|Pancerz|Hełm|Umiejętności|Siła|Tak|Nie|Włącz|Wyłącz",
     "Nie wiem, kto otworzył bramę, ale strażnicy szukają go już od rana. Jeśli chcesz się przedostać do zamku, musisz poczekać do nocy i przejść przez kanały. Uważaj na szczury, są większe niż myślisz."),
    (["cp1250", "iso8859-2", "iso8859-16"], "Salvează|Ieşire|Joc nou|Încarcă|Apărare|Armură|Scut|Da|Nu|Înapoi",
     "Nu ştiu cine a deschis poarta, dar soldaţii îl caută de azi dimineaţă. Dacă vrei să ajungi la castel, trebuie să aştepţi până se face noapte şi să treci pe sub pod. Ai grijă de tine, că drumul este lung."),
    (CYRILLIC, "Сохранить|Выход|Новая игра|Загрузить|Статус|Уровень|Атака|Защита|Разум|Ловкость|Оружие|Щит|Броня|Шлем|Аксессуар|Файл|Да|Нет",
     "Старик сказал, что никто не открывал эту дверь уже сто лет. Если ты хочешь попасть туда, возьми с собой фонарь и не оглядывайся. Говорят, что в башне живёт дракон, но я его никогда не видел."),
    (["cp1251", "koi8-u", "iso8859-5"], "Зберегти|Вихід|Нова гра|Завантажити|Рівень|Атака|Захист|Зброя|Щит|Обладунок|Так|Ні",
     "Дід сказав, що ніхто не відчиняв цих дверей уже сто років. Якщо хочеш потрапити туди, візьми із собою ліхтар і не озирайся. Кажуть, що у вежі живе дракон, але я його ніколи не бачив."),
    (["cp1253", "iso8859-7", "cp737"], "Αποθήκευση|Έξοδος|Νέο παιχνίδι|Φόρτωση|Επίθεση|Άμυνα|Όπλο|Ασπίδα|Πανοπλία|Ναι|Όχι",
     "Ο γέρος είπε ότι κανείς δεν έχει ανοίξει αυτή την πόρτα εδώ και εκατό χρόνια. Αν θέλεις να πας εκεί, πάρε μαζί σου το φανάρι και μην κοιτάξεις πίσω. Λένε ότι στον πύργο ζει ένας δράκος."),
    (["cp1255", "iso8859-8", "cp862", "cp424"], "שמירה|יציאה|משחק חדש|טעינה|התקפה|הגנה|נשק|מגן|שריון|קסדה|כן|לא",
     "הזקן אמר שאף אחד לא פתח את הדלת הזאת כבר מאה שנה. אם אתה רוצה להגיע לשם, קח איתך את הפנס ואל תסתכל אחורה. אומרים שבמגדל גר דרקון, אבל אני אף פעם לא ראיתי אותו."),
    (["cp1256", "iso8859-6", "cp864"], "حفظ|خروج|لعبة جديدة|تحميل|هجوم|دفاع|سلاح|درع|خوذة|نعم|لا",
     "قال الرجل العجوز إن أحدا لم يفتح هذا الباب منذ مئة عام. إذا كنت تريد الذهاب إلى هناك فخذ معك المصباح ولا تنظر إلى الخلف. يقال إن في البرج تنينا كبيرا لكنني لم أره أبدا في حياتي."),
    (["cp1254", "iso8859-9", "cp857"], "Kaydet|Çıkış|Yeni Oyun|Yükle|Saldırı|Savunma|Çeviklik|Silah|Kalkan|Zırh|Miğfer|Evet|Hayır",
     "Yaşlı adam bu kapıyı yüz yıldır kimsenin açmadığını söyledi. Oraya gitmek istiyorsan yanına feneri al ve arkana bakma. Kulede bir ejderha yaşadığını söylüyorlar, ama ben onu hiç görmedim."),
    (["cp874", "tis-620"], "บันทึก|ออก|เริ่มเกมใหม่|โหลด|โจมตี|ป้องกัน|อาวุธ|โล่|เกราะ|ใช่|ไม่",
     "ชายชราบอกว่าไม่มีใครเปิดประตูนี้มาร้อยปีแล้ว ถ้าอยากไปที่นั่นให้เอาตะเกียงไปด้วยและอย่าหันกลับมามอง เขาว่ากันว่ามีมังกรอยู่ในหอคอย แต่ฉันไม่เคยเห็นมันเลย"),
    (["cp1258"], "Lưu|Thoát|Trò chơi mới|Tải|Tấn công|Phòng thủ|Vũ khí|Khiên|Có|Không",
     "Ông già nói rằng không ai mở cánh cửa này trong một trăm năm qua. Nếu bạn muốn đến đó, hãy mang theo đèn và đừng nhìn lại."),
    (["cp1257", "iso8859-13", "iso8859-4"], "Išsaugoti|Išeiti|Naujas žaidimas|Įkelti|Gynyba|Šarvai|Taip|Ne",
     "Senis pasakė, kad niekas šių durų neatidarė jau šimtą metų. Jei nori ten patekti, pasiimk žibintą ir neatsigręžk atgal."),
    (JAPANESE, "セーブ|ゲーム終了|ニューゲーム|コンティニュー|シャットダウン|レベル|攻撃力|防御力|精神力|敏捷性|武器|盾|鎧|兜|装飾品|正常|はい|いいえ|ﾃﾞｰﾀ|タイトル1|システム|乗り物|ゲームオーバー|草原",
     "塔に住む老人の話では、この扉はもう百年も開いていないそうだ。そこへ行きたいなら、明かりを持って行きなさい。決して後ろを振り返ってはいけないよ。「わかりました。気をつけて行ってきます！」　モンスターは見た目よりも強いらしい。"),
    (["cp949", "euc-kr", "johab", "iso2022-kr"], "저장하기|게임 종료|처음부터|이어하기|끝내기|레벨|공격력|방어력|정신력|민첩성|무기|방패|갑옷|투구|장식품|정상|예|아니오|타이틀|시스템|탈것|게임오버|초원",
     "탑에 사는 노인의 말로는 이 문은 벌써 백 년 동안 열린 적이 없다고 한다. 그곳에 가고 싶다면 등불을 가지고 가거라. 절대로 뒤를 돌아보면 안 된다. \"알겠습니다. 조심해서 다녀오겠습니다!\" 몬스터는 보기보다 강한 것 같다."),
    (CHINESE, "保存|退出游戏|新的游戏|读取进度|等级|攻击力|防御力|精神力|敏捷性|武器|盾牌|铠甲|头盔|饰品|正常|是|否|标题|系统|交通工具|游戏结束|草原",
     "塔里的老人说，这扇门已经有一百年没有人打开过了。如果你想去那里，就带上灯笼，千万不要回头看。“我知道了，我会小心的！”听说怪物比看起来的要强得多，所以我们先去买一些药吧。"),
    (["cp950", "big5", "big5hkscs", "gb18030"], "儲存|離開遊戲|新的遊戲|讀取進度|等級|攻擊力|防禦力|精神力|敏捷性|武器|盾牌|鎧甲|頭盔|飾品|正常|是|否|標題|系統|交通工具|遊戲結束|草原",
     "塔裡的老人說，這扇門已經有一百年沒有人打開過了。如果你想去那裡，就帶上燈籠，千萬不要回頭看。「我知道了，我會小心的！」聽說怪物比看起來的要強得多，所以我們先去買一些藥吧。"),
]
# Codes of all texts of the system and the words in a database; few of them are looked at
SYSTEM_TEXTS = [0x0B, 0x0C, 0x0D, 0x11, 0x12, 0x13, 0x14, 0x54, 0x64]
SYSTEM_SOUNDS = [*range(0x1F, 0x27), *range(0x29, 0x35)]
TERMS = range(0x01, 0x9A)


def samples():
    """The texts in every encoding: menus, sentences and both."""
    result = [b""]
    for encodings, menu, sentences in TEXTS:
        for text in (menu.replace("|", " "), sentences, menu.replace("|", " ") + sentences):
            result += [text.encode(encoding, "ignore") for encoding in (*encodings, *UNICODE)]
    return result


def words():
    for encodings, menu, sentences in TEXTS:
        for word in menu.split("|") + re.split("[ 、。，]", sentences):
            yield from (word.encode(encoding, "ignore") for encoding in (*encodings, "utf-8", "utf-16-le"))


def damage(rng, text):
    text = bytearray(text)
    for _ in range(rng.randrange(1, 5)):
        if not text:
            break
        at = rng.randrange(len(text))
        kind = rng.randrange(3)
        if kind == 0:
            text[at] = rng.randrange(256)
        elif kind == 1:
            del text[at]
        else:
            text.insert(at, rng.randrange(256))
    return bytes(text)


def random_bytes(rng, length):
    """Few different bytes are often frequent letters somewhere."""
    pool = range(256) if rng.randrange(2) else rng.sample(range(256), rng.randrange(1, 12))
    return bytes(rng.choices(pool, k=rng.randrange(length)))


ESCAPES = [b"\x1b" + rest for rest in (
    b"$(C", b"$(D", b"$@", b"$A", b"$B", b"&@", b"(B", b"(H", b"(I", b"(J", b".A", b".F", b"$)C", b"$)A", b"$)G", b"$*H", b"$)E",
    b"$+I", b"$+J", b"$+K", b"$+L", b"$+M", b"N", b"O", b"", b"$", b"$+N")] + [b"\x0e", b"\x0f", b"ab"]
# Characters of three and four bytes, whole and broken
LONG = [b"\x8f\xa4\xa2", b"\x8f\xb0\xa1", b"\x8fa\xa1", b"\x8f\xb0\xa0", b"\x8f\xb0", b"\x81\x30\x81\x30", b"\xfe\x39\xfe\x39",
        b"\x81\x30\x80", b"\x81\x3a\x81\x30", b"\x81\x30\x81\x2f", b"\xa4\xa2", b"\x8e\xb1", b"\x8e\xa0", b"a"]
MARKS = [b"\xef\xbb\xbf", b"\xfe\xff", b"\xff\xfe", b"\0\0\xfe\xff", b"\xff\xfe\0\0", b"\xff\xfe\0", b"\xef\xbb", b"\0"]


def texts(check, rng, rounds):
    whole = samples()
    yield "texts", whole
    yield "words", words()
    yield "short pieces", [text[:n] for text in whole for n in range(0, 40)]
    yield "pieces", [text[a:a + rng.randrange(1, 200)] for text in whole for a in (rng.randrange(len(text) + 1) for _ in range(10))]
    # Some detectors look at the first 8192 bytes only, and liblcf repeats texts up to 100 bytes
    yield "repeated", [(text * 200)[:n] for text in whole[::4] for n in (100, 101, 8191, 8192, 8193, 20000)]
    yield "mixed", [b" ".join(rng.sample(whole, 2)) for _ in range(rounds)]
    yield "a mark in front", [mark + text for mark in MARKS for text in (b"", b"a", b"ab", b"abc", *whole[::7])]
    yield "damaged", [damage(rng, text[:rng.randrange(1, 400)]) for text in whole for _ in range(rounds // 100)]
    yield "one byte", [bytes([a]) * n for a in range(256) for n in (1, 2, 3, 9, 10, 11, 50, 300)]
    # Every pair of letters with a space, one after the other
    yield "two bytes", [b" ".join(bytes([a, b]) for b in range(first, first + 8)) for a in range(256) for first in range(0, 256, 8)]
    borders = [c.to_bytes(4, "big") for c in (0, 0x7F, 0xD7FF, 0xD800, 0xDFFF, 0xE000, 0x10FFFE, 0x10FFFF, 0x110000, 0x7FFFFFFF, 0x80000000, 0xFEFF)]
    yield "four bytes", [b"".join(rng.choices(borders, k=n))[::order] for n in range(1, 30) for order in (1, -1) for _ in range(20)]
    for length in (12, 100, 3000):
        yield f"random bytes up to {length}", [random_bytes(rng, length) for _ in range(rounds * 1000 // (length + 100))]
    yield "escapes", [b"".join(rng.choices(ESCAPES[rng.randrange(20):], k=rng.randrange(1, 14))) for _ in range(rounds * 5)]
    yield "long characters", [b"".join(rng.choices(rng.sample(LONG, rng.randrange(1, 5)), k=rng.randrange(1, 80))) for _ in range(rounds * 5)]
    files = [file for file in sorted(Path(check.options.data).glob("*/*")) if file.suffix in (".ldb", ".lmt", ".lmu", ".ini", ".txt")]
    yield "files of the test games", [file.read_bytes()[:200_000] for file in files]


def number(n):
    result = [n & 0x7F]
    while n := n >> 7:
        result.append(n & 0x7F | 0x80)
    return bytes(reversed(result))


def chunks(fields):
    return b"".join(number(code) + number(len(data)) + data for code, data in sorted(fields.items())) + b"\0"


def database(texts):
    """A database with texts by (chunk, field): 0x15 are the words, 0x16 is the system."""
    system, terms = ({field: data for (chunk, field), data in texts.items() if chunk == wanted} for wanted in (0x16, 0x15))
    system = {field: chunks({1: data}) if field in SYSTEM_SOUNDS else data for field, data in system.items()}
    return number(11) + b"LcfDataBase" + chunks({0x15: chunks(terms), 0x16: chunks(system)})[:-1]


def databases(check, rng, rounds):
    fields = [(0x16, field) for field in SYSTEM_TEXTS + SYSTEM_SOUNDS] + [(0x15, field) for field in TERMS]
    # A single text in UTF-8 changes the result, so it shows whether the field is looked at
    yield "databases with one text", [database({field: "あいうえおか".encode()}) for field in fields]
    lists = [[word for word in (word.encode(encodings[0], "ignore") for word in menu.split("|")) if word] for encodings, menu, _ in TEXTS]
    cases = []
    for _ in range(rounds * 5):
        some = rng.sample(fields, rng.randrange(1, len(fields)))
        pool = rng.choice(lists)
        cases.append(database({field: rng.choice(pool) for field in some}))
    yield "databases with random texts", cases
    yield "databases of the test games", [file.read_bytes() for file in sorted(Path(check.options.data).glob("*/RPG_RT.ldb"))]


def main():
    check = Check.from_args(__doc__)
    rng = random.Random(check.options.seed)
    rounds = check.options.rounds or 400
    for command, groups in (("detect", texts), ("detect-database", databases)):
        for name, cases in groups(check, rng, rounds):
            lines = "".join(case.hex() + "\n" for case in cases).encode()
            original, port = (check.run(program, ["text", command], lines) for program in (check.cpp, check.rust))
            if original[0] != 0 or original[1].count(b"\n") != lines.count(b"\n"):
                sys.exit(f"{name}: the original did not answer everything {original[2][-200:]!r}")
            check.record(name, original[:2], port[:2], original[2], port[2])
            print(f"{name}: {lines.count(10)}")
    return check.report()


if __name__ == "__main__":
    sys.exit(main())
