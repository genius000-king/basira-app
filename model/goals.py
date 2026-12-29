"""Screens with a goal and the right decisions, made in any number: what the one network learns to decide from.

Each has a goal in words, the elements of a screen in reading order, and the truth: what is to be done with each element, which one is to be pressed next, and which words of the goal belong into a field.
The truth is known because the screen was made from it; no other model was asked. Questions with knowledge in them come from open collections and are handed in by the caller."""
from __future__ import annotations

import random

P = lambda en, ar: (en, ar)                                                                # everything is there in both languages; the screen and the goal need not speak the same
FIRST = [P("Omar", "عمر"), P("Sara", "سارة"), P("Lina", "لينا"), P("Yusuf", "يوسف"), P("Huda", "هدى"), P("Khalid", "خالد"), P("Maria", "ماريا"), P("John", "جون"), P("Noura", "نورة"), P("Peter", "بيتر"), P("Aisha", "عائشة"), P("Tariq", "طارق")]
LAST = [P("Hassan", "حسن"), P("Nasser", "ناصر"), P("Miller", "ميلر"), P("Faris", "فارس"), P("Rossi", "روسي"), P("Haddad", "حداد"), P("Novak", "نوفاك"), P("Salem", "سالم"), P("Brown", "براون"), P("Mansour", "منصور")]
CITY = [P("Riyadh", "الرياض"), P("Jeddah", "جدة"), P("Cairo", "القاهرة"), P("Berlin", "برلين"), P("London", "لندن"), P("Dubai", "دبي"), P("Amman", "عمّان"), P("Paris", "باريس"), P("Dammam", "الدمام"), P("Rome", "روما"), P("Tunis", "تونس")]
LAND = [P("Saudi Arabia", "السعودية"), P("Egypt", "مصر"), P("Germany", "ألمانيا"), P("Jordan", "الأردن"), P("France", "فرنسا"), P("Italy", "إيطاليا"), P("Morocco", "المغرب"), P("Japan", "اليابان")]
JOB = [P("Teacher", "معلم"), P("Nurse", "ممرض"), P("Driver", "سائق"), P("Engineer", "مهندس"), P("Cook", "طباخ"), P("Cashier", "محاسب صندوق"), P("Gardener", "بستاني"), P("Designer", "مصمم")]
r_ = lambda s: (s, s)


def person(R):
    a, b = R.choice(FIRST), R.choice(LAST); mail = f"{a[0]}.{b[0]}{R.choice(['', R.randint(2, 99)])}@{R.choice(['example.com', 'mail.example.org', 'post.example.net'])}".lower()
    return {"first": a, "last": b, "full": (f"{a[0]} {b[0]}", f"{a[1]} {b[1]}"), "mail": r_(mail), "phone": r_(R.choice(["+966 5", "05", "+49 17", "+20 10"]) + "".join(str(R.randint(0, 9)) + (" " if i in (1, 4) else "") for i in range(8))), "city": R.choice(CITY), "land": R.choice(LAND), "job": R.choice(JOB),
            "street": r_(f"{R.choice(['Palm Street', 'King Road', 'Lake View', 'Station Road', 'Garden Lane'])} {R.randint(1, 200)}"), "zip": r_(str(R.randint(10000, 99999))), "born": r_(f"{R.randint(1, 28):02d}/{R.randint(1, 12):02d}/{R.randint(1950, 2008)}"), "firm": r_(R.choice(["Blue Hill Ltd", "Orbit Works", "Al Noor Trading", "Greenfield GmbH", "Delta Foods"])),
            "user": r_(f"{a[0].lower()}{R.randint(10, 999)}"), "years": r_(str(R.randint(1, 30))), "people": r_(str(R.randint(1, 9))), "date": r_(f"2027-{R.randint(1, 12):02d}-{R.randint(1, 28):02d}"), "note": r_(R.choice(["Please call before you come.", "The bell does not work.", "I am allergic to nuts.", "Leave it with the neighbour.", "A window seat would be nice."]))}


# key: what the screen may call it, what the goal may call it
NAMES = {"first": ([P("First name", "الاسم الأول"), P("Given name", "الاسم الأول")], [P("first name", "الاسم الأول")]), "last": ([P("Last name", "اسم العائلة"), P("Surname", "اللقب"), P("Family name", "اسم العائلة")], [P("last name", "اسم العائلة")]), "full": ([P("Full name", "الاسم الكامل"), P("Name", "الاسم"), P("Your name", "اسمك"), P("Contact person", "الشخص المسؤول")], [P("name", "الاسم")]),
         "mail": ([P("E-mail", "البريد الإلكتروني"), P("Email address", "عنوان البريد"), P("Your e-mail", "بريدك")], [P("e-mail", "البريد")]), "phone": ([P("Phone", "الهاتف"), P("Mobile number", "رقم الجوال"), P("Telephone", "رقم الهاتف")], [P("phone", "الجوال")]), "city": ([P("City", "المدينة"), P("Town", "المدينة")], [P("city", "المدينة")]), "land": ([P("Country", "الدولة"), P("Country of residence", "بلد الإقامة")], [P("country", "الدولة")]),
         "job": ([P("Position", "الوظيفة"), P("Occupation", "المهنة"), P("Job", "العمل")], [P("job", "الوظيفة")]), "street": ([P("Street and number", "الشارع والرقم"), P("Address", "العنوان"), P("Address line 1", "العنوان، السطر الأول")], [P("address", "العنوان")]), "zip": ([P("Postal code", "الرمز البريدي"), P("ZIP", "الرمز البريدي")], [P("postal code", "الرمز البريدي")]), "born": ([P("Date of birth", "تاريخ الميلاد"), P("Born on", "تاريخ الميلاد")], [P("born on", "تاريخ الميلاد")]),
         "firm": ([P("Company", "الشركة"), P("Organisation", "المؤسسة")], [P("company", "الشركة")]), "user": ([P("User name", "اسم المستخدم"), P("Choose a user name", "اختر اسم مستخدم")], [P("user name", "اسم المستخدم")]), "years": ([P("Years of experience", "سنوات الخبرة")], [P("years of experience", "سنوات الخبرة")]), "people": ([P("Number of guests", "عدد الضيوف"), P("Persons", "عدد الأشخاص")], [P("guests", "عدد الضيوف")]), "date": ([P("Date", "التاريخ"), P("Day of arrival", "يوم الوصول")], [P("date", "التاريخ")]), "note": ([P("Remarks", "ملاحظات"), P("Message", "الرسالة"), P("Anything else?", "شيء آخر؟")], [P("note", "ملاحظة")])}
LISTS = {"city": CITY, "land": LAND, "job": JOB}
ONE = [(P("Working hours", "ساعات العمل"), [P("Full time", "دوام كامل"), P("Part time", "دوام جزئي"), P("Weekends only", "نهاية الأسبوع فقط")]), (P("Delivery", "التوصيل"), [P("Standard", "عادي"), P("Express", "سريع"), P("Pick up in the shop", "استلام من المتجر")]), (P("Payment", "الدفع"), [P("Card", "بطاقة"), P("Cash", "نقدًا"), P("Bank transfer", "تحويل بنكي")]), (P("Size", "المقاس"), [P("Small", "صغير"), P("Medium", "متوسط"), P("Large", "كبير")]),
       (P("Seat", "المقعد"), [P("Window", "نافذة"), P("Aisle", "ممر"), P("No preference", "لا يهم")]), (P("Theme", "المظهر"), [P("Light", "فاتح"), P("Dark", "داكن"), P("As the system", "حسب النظام")]), (P("Room", "الغرفة"), [P("Single room", "غرفة مفردة"), P("Double room", "غرفة مزدوجة"), P("Suite", "جناح")]), (P("Who can see my profile?", "من يرى ملفي؟"), [P("Everyone", "الجميع"), P("My contacts", "جهات اتصالي"), P("Nobody", "لا أحد")])]
TICK = [(P("newsletter", "النشرة البريدية"), P("Send me the newsletter", "أرسلوا لي النشرة البريدية")), (P("gift wrapping", "تغليف هدية"), P("Gift wrapping", "تغليف كهدية")), (P("parking space", "موقف سيارة"), P("I need a parking space", "أحتاج موقف سيارة")), (P("breakfast", "إفطار"), P("With breakfast", "مع الإفطار")), (P("notifications", "الإشعارات"), P("Show notifications", "إظهار الإشعارات")), (P("usage statistics", "إحصاءات الاستخدام"), P("Send usage statistics", "إرسال إحصاءات الاستخدام")), (P("automatic updates", "التحديث التلقائي"), P("Install updates by itself", "تثبيت التحديثات تلقائيًا")), (P("sound", "الصوت"), P("Play sounds", "تشغيل الأصوات"))]
SEND = [P("Send", "إرسال"), P("Submit", "إرسال"), P("Continue", "متابعة"), P("Next", "التالي"), P("Save", "حفظ"), P("Book now", "احجز الآن"), P("Create account", "إنشاء حساب"), P("Place order", "تأكيد الطلب"), P("Confirm", "تأكيد"), P("Apply", "تطبيق")]
AWAY = [P("Cancel", "إلغاء"), P("Back", "رجوع"), P("Reset", "إعادة تعيين"), P("Help", "مساعدة"), P("Close", "إغلاق"), P("Home", "الرئيسية"), P("Log in", "تسجيل الدخول"), P("About us", "من نحن"), P("Print", "طباعة"), P("Share", "مشاركة")]
THANKS = [P("Thank you. We have received it.", "شكرًا لك، وصلنا طلبك."), P("Your order was placed.", "تم تأكيد طلبك."), P("All changes were saved.", "حُفظت كل التغييرات."), P("Your booking is confirmed.", "تم تأكيد حجزك."), P("Application sent.", "أُرسل الطلب.")]
WRONG = [P("Page not found (404)", "الصفحة غير موجودة"), P("The connection was lost.", "انقطع الاتصال."), P("Your account is locked. Please call us.", "حسابك مقفل، اتصل بنا."), P("This offer has ended.", "انتهى هذا العرض.")]


class Page:
    """The elements as they are written down, with the truth beside each."""
    def __init__(self, R, ar): self.R, self.ar, self.e, self.act, self.span, self.next, self.y = R, ar, [], [], [], None, R.uniform(.05, .15)
    def add(self, role, name, act="leave", span=None, state=(), new=True, x=None, w=None):
        R = self.R
        if new: self.y += R.uniform(.02, .055)
        x = R.uniform(.05, .3) if x is None else x; w = w or R.uniform(.1, .4); h = R.uniform(.015, .035); y = self.y % 1.6; st = [*state] + (["below"] if y > 1 else [])
        self.e.append({"name": name if isinstance(name, str) else name[self.ar], "role": role, "state": st, "box": [round(v, 4) for v in (x, y, min(1, x + w), y + h)]}); self.act.append(act); self.span.append(span); return len(self.e) - 1
    def end(self, goal, next): return {"goal": goal, "elements": self.e, "act": self.act, "words": self.span, "next": next}


def buttons(p, R, keep=None):
    """The way on among buttons that lead elsewhere -> its number"""
    a = [(x, False) for x in R.sample(AWAY, R.randint(0, 3))] + [(keep or R.choice(SEND), True)]; R.shuffle(a); at = None
    for i, (x, k) in enumerate(a):
        n = p.add(R.choice(["button", "button", "button", "link"]) if not k else "button", x, new=i == 0)
        if k: at = n
    return at


def top(p, R):
    for x in R.sample(AWAY, R.randint(0, 4)): p.add("link", x, new=False)
    if R.random() < .7: p.add("text", R.choice([P("Registration", "التسجيل"), P("Your details", "بياناتك"), P("Settings", "الإعدادات"), P("Booking", "الحجز"), P("Order", "الطلب"), P("Welcome", "مرحبًا")]))


def form(R):
    """Fields, lists, options and boxes. Some are already right, some are wrong, some the goal does not speak of."""
    ar, ga = R.random() < .35, R.random() < .35; p, d = Page(R, ar), person(R); keys = R.sample(list(NAMES), R.randint(1, 7)); told = [k for k in keys if R.random() < .85]; more = R.sample([k for k in NAMES if k not in keys], R.randint(0, 3)); parts = []; at = {}
    for k in told + more: parts.append((k, NAMES[k][1][0][ga], d[k][ga] if k in LISTS else d[k][ga]))
    ones = R.sample(ONE, R.randint(0, 2)); want = [(q, o, R.randrange(len(o)) if R.random() < .85 else None) for q, o in ones]; ticks = [(g, s, R.choice([True, False, None])) for g, s in R.sample(TICK, R.randint(0, 3))]
    say = [("k", x) for x in parts] + [("o", x) for x in want if x[2] is not None] + [("t", x) for x in ticks if x[2] is not None]; R.shuffle(say); style = R.randrange(3)
    goal = R.choice([("Fill in the form and send it.", "عبّئ النموذج وأرسله."), ("Complete this page.", "أكمل هذه الصفحة."), ("Register with these details.", "سجّل بهذه البيانات."), ("Do this for me:", "سوِّ لي هذا:")])[ga]
    for kind, x in say:
        goal += "\n" if style == 1 else " "
        if kind == "k": goal += f"{x[1]}: " if style < 2 or ga else R.choice([f"the {x[1]} is ", f"{x[1]} "]); at[x[0]] = (len(goal), len(goal) + len(x[2])); goal += x[2] + ("" if style == 1 else R.choice([",", ".", ";"]))
        elif kind == "o": goal += f"{x[0][ga].rstrip('?؟')}: {x[1][x[2]][ga].lower()}."
        else: goal += (R.choice(["{} please.", "With {}.", "I want {}."]) if x[2] else R.choice(["No {}.", "Without {}.", "I do not want {}."])).format(x[0][0]) if not ga else (("مع {}." if x[2] else "بدون {}.").format(x[0][1]))
    top(p, R); rows = [("k", k) for k in keys] + [("o", x) for x in want] + [("t", x) for x in ticks]
    if R.random() < .6: R.shuffle(rows)
    done = R.random() < .35                                                                # the page as it looks after the work: nothing left to do but to go on
    for kind, x in rows:
        ready = done or R.random() < .08
        if kind == "k":
            name = R.choice(NAMES[x][0]); label = R.random() < .5
            if label: p.add("text", name)
            if x in LISTS and R.random() < .7:
                o = R.sample(LISTS[x], R.randint(3, len(LISTS[x]))); o = o if d[x] in o or x not in told else o[1:] + [d[x]]; o = sorted(o, key=lambda v: v[ar]) if R.random() < .5 else o; p.add("field", name, state=["filled"] if ready and x in told else [], new=not label)
                for v in o: p.add("option", v, "on" if v == d[x] and x in told and not ready else "leave", state=["on"] if v == d[x] and x in told and ready else [], new=False)
            else: p.add("field", name if not (ready and x in told) else (f"{name[0]}: {d[x][ga]}", f"{name[1]}: {d[x][ga]}"), "write" if x in told and not ready else "leave", at.get(x) if not ready else None, ["filled"] if ready and x in told else [], new=not label)
        elif kind == "o":
            p.add("text", x[0]); now = x[2] if ready else R.choice([None, None, None, R.randrange(len(x[1]))])
            for i, v in enumerate(x[1]): p.add("radio", v, "on" if i == x[2] and now != i else "leave", state=["on"] if now == i else [], new=R.random() < .5)
        else:
            now = x[2] if ready and x[2] is not None else R.random() < .3; p.add("checkbox", x[1], "leave" if x[2] is None or x[2] == now else "on" if x[2] else "off", state=["on"] if now else [])
    return p.end(goal, buttons(p, R))


def quiz(R, bank):
    """Questions of an open collection: (question, options, number of the right one)"""
    ar = R.random() < .2; p = Page(R, ar); goal = R.choice([("Solve the quiz.", "حل الاختبار."), ("Answer all questions correctly and go on.", "أجب عن كل الأسئلة إجابة صحيحة وتابع."), ("Solve the questions on every page and submit them.", "حل الأسئلة في كل صفحة وأرسلها.")])[R.random() < .3]; done = R.random() < .25; top(p, R)
    for i, (q, o, k) in enumerate(R.sample(bank, R.randint(1, 5))):
        if R.random() < .4: p.add("text", (f"Question {i + 1}", f"السؤال {i + 1}"))
        p.add("text", q); role = R.choice(["radio", "radio", "radio", "option", "button"])
        if role == "button" and i: role = "radio"
        if role == "option": p.add("field", "", state=["filled"] if done else [])
        order = list(range(len(o))); R.shuffle(order)
        for j in order: p.add("radio" if role == "button" else role, o[j], "on" if j == k and not done else "leave", state=["on"] if j == k and done else [], new=role != "option")
    return p.end(goal, buttons(p, R, R.choice([P("Next page", "الصفحة التالية"), P("Submit quiz", "إرسال الاختبار"), P("Next", "التالي"), P("Check answers", "تحقق من الإجابات"), P("Continue", "متابعة")])))


THING = [("lamp", "مصباح"), ("notebook", "دفتر"), ("bag", "حقيبة"), ("chair", "كرسي"), ("cup", "كوب"), ("shirt", "قميص"), ("phone case", "غطاء جوال"), ("water bottle", "قارورة ماء"), ("pen", "قلم"), ("headphones", "سماعات")]
COLOUR = [("black", "أسود"), ("white", "أبيض"), ("blue", "أزرق"), ("red", "أحمر"), ("green", "أخضر"), ("grey", "رمادي")]
EXTRA = [("small", "صغير"), ("large", "كبير"), ("with lid", "بغطاء"), ("of wood", "من الخشب"), ("of steel", "من الحديد"), ("for children", "للأطفال")]


def shop(R):
    """One thing among many that are like it; afterwards the basket."""
    ar, ga = R.random() < .3, R.random() < .3; p = Page(R, ar); t = R.sample(THING, R.randint(1, 3)); all_ = [(a, c, e, R.randint(5, 200)) for a in t for c in R.sample(COLOUR, R.randint(1, 4)) for e in R.sample([None, *EXTRA], R.randint(1, 2))]; R.shuffle(all_); all_ = all_[:R.randint(2, 12)]; w = R.choice(all_)
    say = lambda x, l: (f"{x[0][0]}, {x[1][0]}" + (f", {x[2][0]}" if x[2] else "")) if not l else (f"{x[0][1]} {x[1][1]}" + (f" {x[2][1]}" if x[2] else "")); clash = [x for x in all_ if x[0] == w[0] and x[1] == w[1] and x is not w]
    goal = (f"Buy the {w[1][0]} {w[0][0]}" + (f" ({w[2][0]})" if w[2] else " (the plain one)" if clash else "") + ".") if not ga else f"اشترِ {say(w, 1)}" + (" (العادي)" if clash and not w[2] else "") + "."; top(p, R); done = R.random() < .3; hit = None
    basket = p.add("button", (f"Basket ({int(done)})", f"السلة ({int(done)})"))
    for x in all_:
        n = (say(x, 0).capitalize(), say(x, 1)); p.add("text", n); p.add("text", (f"{x[3]} riyals", f"{x[3]} ريال"), new=False); k = p.add("button", (f"Add to basket: {n[0]}", f"أضف إلى السلة: {n[1]}"), new=False)
        if x is w: hit = k
    s = p.end(goal, basket if done else hit)
    if done: s["past"] = f'pressed "{p.e[hit]["name"]}"'
    return s


def pages(R):
    """Lists of messages or files, and settings behind tabs: the way to a thing that is not on this screen yet."""
    ar = R.random() < .3
    if R.random() < .5:
        p = Page(R, ar); who = R.sample([(a, b) for a in FIRST for b in LAST], R.randint(3, 9)); topic = [P("Invoice for March", "فاتورة مارس"), P("Dinner on Thursday?", "عشاء الخميس؟"), P("Photos from the trip", "صور الرحلة"), P("Your appointment", "موعدك"), P("Two books are due", "كتابان مستحقان"), P("New timetable", "جدول جديد"), P("Contract to sign", "عقد للتوقيع"), P("You have WON a phone!!!", "لقد ربحت جوالًا!!!"), P("Minutes of the meeting", "محضر الاجتماع")]; R.shuffle(topic); w = R.randrange(len(who)); hit = None; by = R.random() < .5
        if by: goal = f"Open the message from {who[w][0][0]} {who[w][1][0]}."
        else: goal = f"Open the message about: {topic[w][0].rstrip('?!').lower()}."
        for x in R.sample([P("Inbox", "الوارد"), P("Sent", "المرسل"), P("Drafts", "المسودات"), P("Spam", "غير المرغوب"), P("Write", "كتابة")], 3): p.add("link", x, new=False)
        for i, (a, b) in enumerate(who):
            p.add("text", (f"{a[0]} {b[0]}", f"{a[1]} {b[1]}")); k = p.add(R.choice(["link", "button"]), topic[i], new=False)
            if i == w: hit = k
        return p.end(goal, hit)
    p = Page(R, ar); T = [(P("Appearance", "المظهر"), [P("a dark theme", "مظهر داكن"), P("larger text", "خطًا أكبر"), P("another background picture", "خلفية أخرى")]), (P("Notifications", "الإشعارات"), [P("no messages while I work", "بدون رسائل وقت العمل"), P("the sound of new messages off", "إيقاف صوت الرسائل")]), (P("Language and region", "اللغة والمنطقة"), [P("everything in Arabic", "كل شيء بالعربية"), P("the week to begin on Sunday", "بداية الأسبوع الأحد")]), (P("Privacy", "الخصوصية"), [P("nobody to see my profile", "ألا يرى أحد ملفي"), P("the browsing history deleted", "حذف سجل التصفح")]), (P("Network", "الشبكة"), [P("another Wi-Fi", "شبكة واي فاي أخرى"), P("a VPN", "اتصال VPN")]), (P("Sound", "الصوت"), [P("a louder microphone", "ميكروفونًا أعلى")]), (P("Printers", "الطابعات"), [P("a new printer", "طابعة جديدة")]), (P("Keyboard", "لوحة المفاتيح"), [P("another shortcut for screenshots", "اختصارًا آخر للقطة الشاشة")])]
    R.shuffle(T); T = T[:R.randint(3, 8)]; w = R.randrange(1, len(T)); ga = R.random() < .3; goal = ("I want {} (in the settings)." if not ga else "أريد {} (من الإعدادات).").format(R.choice(T[w][1])[ga]); at = [p.add("tab", t, state=["on"] if i == 0 else [], new=R.random() < .5) for i, (t, _) in enumerate(T)]; p.add("text", T[0][0]); p.add("checkbox", R.choice(TICK)[1]); buttons(p, R)
    return p.end(goal, at[w])


def keep(R):
    """A document and the window that asks for its name."""
    ar = R.random() < .3; p = Page(R, ar); path = f"{R.choice(['/home/user/Documents/', '/home/user/', 'C:\\\\Users\\\\me\\\\Documents\\\\', '~/Desktop/', ''])}{R.choice(['list', 'letter', 'report', 'plan', 'notes', 'budget'])}{R.choice(['', '-2', '_new'])}.{R.choice(['txt', 'odt', 'docx', 'md', 'csv'])}"; ga = R.random() < .3
    goal = (R.choice(["Write the letter and save it as ", "Save the document as ", "Keep this under the name "]) if not ga else "احفظ المستند باسم "); a = len(goal); goal += path; b = len(goal); goal += R.choice(["", "."]); kind = R.randrange(3)
    if kind == 0:
        for x in R.sample([P("File", "ملف"), P("Edit", "تحرير"), P("View", "عرض"), P("Search", "بحث"), P("Help", "مساعدة")], 4): p.add("menu", x, new=False)
        p.add("document", R.choice(["Dear Sara, thank you for the letter.", "milk eggs bread", "Monday: swimming. Tuesday: school."]), state=["filled", "cursor"]); return p.end(goal, "save")
    p.add("text", R.choice([P("Save As", "حفظ باسم"), P("Save file", "حفظ الملف")])); old = R.random() < .5; full = kind == 2; f = R.choice([P("Name", "الاسم"), P("File name", "اسم الملف"), P("Name:", "الاسم:")])
    p.add("field", f if not full and not old else (f"{f[0]}: {path if full else 'Untitled 1'}",) * 2, "leave" if full else "write", None if full else (a, b), ["cursor"] + (["filled"] if full or old else []))
    for x in R.sample([P("Home", "الرئيسية"), P("Desktop", "سطح المكتب"), P("Documents", "المستندات"), P("Downloads", "التنزيلات")], 3): p.add("button", x)
    p.add("button", P("Create Folder", "إنشاء مجلد")); k = [p.add("button", x, new=False) for x in (P("Cancel", "إلغاء"), P("Save", "حفظ"))]; return p.end(goal, k[1])


def end(R):
    """The goal is reached, or it cannot be reached here, or the screen is not there yet."""
    s = R.choice([form, shop])(R); ar = R.random() < .3; p = Page(R, ar); k = R.random(); top(p, R)
    if k < .55: p.add("text", R.choice(THANKS)); w = "reached"; s["past"] = R.choice(['pressed "Send"', 'pressed "Place order"', 'pressed "Confirm"'])
    elif k < .8: p.add("text", R.choice(WRONG)); w = "help"
    else: p.add("text", R.choice([P("Loading …", "جارٍ التحميل…"), P("Please wait", "الرجاء الانتظار"), P("One moment …", "لحظة…")])); w = "wait"
    for x in R.sample(AWAY, R.randint(0, 2)): p.add("button", x)
    return {**p.end(s["goal"], w), **({"past": s["past"]} if "past" in s else {})}


TOPIC = [(P("Invoice for March", "فاتورة مارس"), P("the invoice", "الفاتورة")), (P("Dinner on Thursday?", "عشاء الخميس؟"), P("dinner", "العشاء")), (P("Photos from the trip", "صور الرحلة"), P("the photos", "الصور")), (P("Your appointment on Monday", "موعدك يوم الاثنين"), P("the appointment", "الموعد")),
         (P("Two books are due", "كتابان مستحقان"), P("the library books", "كتب المكتبة")), (P("New timetable", "جدول جديد"), P("the timetable", "الجدول")), (P("You have WON a phone!!!", "لقد ربحت جوالًا!!!"), P("the phone he is said to have won", "الجوال المزعوم")), (P("Parcel arrives today", "الطرد يصل اليوم"), P("the parcel", "الطرد")), (P("Contract to sign", "عقد للتوقيع"), P("the contract", "العقد"))]
DEED = [(P("Archive", "أرشفة"), P("archive the message about {}", "أرشف رسالة {}")), (P("Report spam", "إبلاغ عن بريد مزعج"), P("report the message about {} as spam", "بلّغ عن رسالة {} كبريد مزعج")), (P("Star", "تمييز بنجمة"), P("star the message about {}", "ضع نجمة على رسالة {}")), (P("Delete", "حذف"), P("delete the message about {}", "احذف رسالة {}")), (P("Mark as unread", "تعليم كغير مقروء"), P("mark the message about {} as unread", "اجعل رسالة {} غير مقروءة"))]
SAY = [P("Yes, that is fine.", "نعم، هذا مناسب."), P("Thank you, I will be there at eight.", "شكرًا، سأكون هناك الساعة الثامنة."), P("Sorry, I cannot come.", "عذرًا، لا أستطيع الحضور."), P("Please send it again.", "أرسله مرة أخرى من فضلك."), P("Received, all is well.", "وصل، وكل شيء بخير.")]


def mail(R):
    """Several things to do in one mailbox, one after the other: which of them is still open? The screen alone does not tell, only what was done so far."""
    ar, ga = R.random() < .3, R.random() < .3; p = Page(R, ar); T = R.sample(TOPIC, R.randint(3, 8)); jobs = []
    for t in R.sample(T, R.randint(1, min(5, len(T)))): jobs.append((t, *((None, R.choice(SAY)) if R.random() < .3 else (R.choice(DEED), None))))
    goal = R.choice([("In the mailbox: ", "في البريد: "), ("", ""), ("Please ", "لو سمحت: ")])[ga]; at = {}
    for i, (t, deed, text) in enumerate(jobs):
        goal += ("" if i == 0 else R.choice([", ", ", ", "; ", ", then "] if not ga else ["، ", "، ثم "]))
        if deed: goal += deed[1][ga].format(t[1][ga])
        else: goal += (f'answer the message about {t[1][0]} with "' if not ga else f'ردّ على رسالة {t[1][1]} بهذا النص "'); at[i] = (len(goal), len(goal) + len(text[ga])); goal += text[ga] + '"'
    goal += "."; order = list(range(len(jobs))); R.shuffle(order) if R.random() < .3 else None; n = R.randint(0, len(jobs)); past, gone = [], set(); word = R.choice([P("Open: ", "فتح: "), P("", "")]); title = lambda t: (word[0] + t[0][0], word[1] + t[0][1])
    for i in order[:n]:
        t, deed, text = jobs[i]; past.append(f'pressed "{title(t)[ar]}"')
        if deed: past.append(f'pressed "{deed[0][ar]}"'); gone |= {t[0]} if deed[0][0] in ("Archive", "Report spam", "Delete") else set()
        else: past += [f'pressed "{R.choice(["Reply", "رد"])}"', f'wrote "{text[ga]}" into "{["Message", "الرسالة"][ar]}"', f'pressed "{["Send", "إرسال"][ar]}"']
    out = lambda s: {**s, **({"past": "; ".join(past)} if past else {})}
    if n == len(jobs) or R.random() < .45:                                                 # the inbox
        p.add("text", P("Inbox", "الوارد")); hit = None
        for t in T:
            if t[0] in gone: continue
            k = p.add(R.choice(["button", "link"]), title(t)); p.add("text", R.choice(FIRST), new=False)
            if n < len(jobs) and t is jobs[order[n]][0]: hit = k
        return out(p.end(goal, "reached" if n == len(jobs) else hit))
    t, deed, text = jobs[order[n]]; past.append(f'pressed "{title(t)[ar]}"')
    if text and R.random() < .6:                                                           # the answer is being written
        past.append(f'pressed "{["Reply", "رد"][ar]}"'); full = R.random() < .3; p.add("text", (f"Reply: {t[0][0]}", f"رد: {t[0][1]}")); p.add("field", ("Message" + f": {text[ga]}" * full, "الرسالة" + f": {text[ga]}" * full), "leave" if full else "write", None if full else at[order[n]], ["filled"] if full else [])
        if full: past.append(f'wrote "{text[ga]}" into "{["Message", "الرسالة"][ar]}"')
        k = [(P("Send", "إرسال"), 1), (P("Cancel", "إلغاء"), 0)]; R.shuffle(k); return out(p.end(goal, [p.add("button", x, new=False) for x, _ in k][[y for _, y in k].index(1)]))
    p.add("text", t[0]); p.add("text", R.choice(FIRST)); B = [(P("Back to inbox", "العودة إلى الوارد"), None), (P("Reply", "رد"), "r"), *((x[0], x) for x in DEED)]; R.shuffle(B); hit = None
    for i, (x, w) in enumerate(B):
        k = p.add("button", x, new=i % 3 == 0)
        if (w == "r" and text) or (deed and w is deed): hit = k
    return out(p.end(goal, hit))


TABS = [(P("Appearance", "المظهر"), [("one", P("Theme", "السمة"), [P("Light", "فاتح"), P("Dark", "داكن")]), ("one", P("Text size", "حجم الخط"), [P("Small", "صغير"), P("Medium", "متوسط"), P("Large", "كبير")])]), (P("Notifications", "الإشعارات"), [("one", P("Sound", "الصوت"), [P("Loud", "عالٍ"), P("Quiet", "هادئ"), P("Off", "مغلق")]), ("tick", P("Messages", "الرسائل"), P("notifications for messages", "إشعارات الرسائل")), ("tick", P("Calls", "المكالمات"), P("notifications for calls", "إشعارات المكالمات"))]),
        (P("Language and region", "اللغة والمنطقة"), [("one", P("Language", "اللغة"), [P("English", "الإنجليزية"), P("Arabic", "العربية"), P("French", "الفرنسية")]), ("one", P("The week begins on", "يبدأ الأسبوع يوم"), [P("Monday", "الاثنين"), P("Saturday", "السبت"), P("Sunday", "الأحد")])]), (P("Privacy", "الخصوصية"), [("one", P("Who can see my profile?", "من يرى ملفي؟"), [P("Everyone", "الجميع"), P("My contacts", "جهات اتصالي"), P("Nobody", "لا أحد")]), ("tick", P("Send usage statistics", "إرسال إحصاءات الاستخدام"), P("usage statistics", "إحصاءات الاستخدام"))]),
        (P("Screen", "الشاشة"), [("one", P("Resolution", "الدقة"), [r_("1280 x 720"), r_("1920 x 1080"), r_("2560 x 1440")]), ("tick", P("Night light", "الإضاءة الليلية"), P("night light", "الإضاءة الليلية"))]), (P("Power", "الطاقة"), [("one", P("Turn the screen off after", "إطفاء الشاشة بعد"), [P("5 minutes", "5 دقائق"), P("15 minutes", "15 دقيقة"), P("Never", "أبدًا")]), ("tick", P("Battery saver", "توفير البطارية"), P("battery saving", "توفير البطارية"))])]


def tabs(R):
    """Settings behind several tabs, wishes for more than one of them: set what is here, go where something is still open, save at the end and not before."""
    ar, ga = R.random() < .3, R.random() < .3; p = Page(R, ar); T = R.sample(TABS, R.randint(2, 5)); W = {}
    for i, (_, S) in enumerate(T):
        for j, x in enumerate(S):
            if R.random() < .55: W[i, j] = R.randrange(len(x[2])) if x[0] == "one" else R.random() < .6
    if not W: W[0, 0] = 1
    say = [(k, (f"{T[k[0]][1][k[1]][1][ga].rstrip('?؟')}: {T[k[0]][1][k[1]][2][v][ga]}" if T[k[0]][1][k[1]][0] == "one" else ("" if v else ("no ", "بدون ")[ga]) + T[k[0]][1][k[1]][2][ga])) for k, v in W.items()]
    if R.random() < .4: R.shuffle(say)
    goal = R.choice([("Change the settings: ", "غيّر الإعدادات: "), ("Settings, please: ", "أريد في الإعدادات: ")])[ga] + ", ".join(x for _, x in say) + R.choice([(". Then save them.", ". ثم احفظها."), (".", ".")])[ga]
    need = sorted({i for i, _ in W}); here = R.choice(need) if R.random() < .75 else R.randrange(len(T)); done = {i for i in need if i != here and R.random() < .5}; ready = here in need and R.random() < .3; past = []
    if R.random() < .12: p.add("text", R.choice([P("Settings saved", "حُفظت الإعدادات"), P("All changes were saved.", "حُفظت كل التغييرات.")])); done, ready, over = set(need), here in need, True
    else: over = False
    for i in [*done, *([here] if ready else [])]:
        past += [f'pressed "{T[i][0][ar]}"'] * (i > 0) + [(f'chose "{x[2][W[i, j]][ar]}" in "{x[1][ar]}"' if x[0] == "one" else f'{"ticked" if W[i, j] else "unticked"} "{x[1][ar]}"') for j, x in enumerate(T[i][1]) if (i, j) in W]
    if over: past.append(f'pressed "{["Save", "حفظ"][ar]}"'); return {**p.end(goal, "reached"), "past": "; ".join(past)}
    at = [p.add(R.choice(["tab", "button"]), t, state=["on"] if i == here else [], new=R.random() < .3) for i, (t, _) in enumerate(T)]; p.add("text", T[here][0])
    for j, x in enumerate(T[here][1]):
        w = W.get((here, j))
        if x[0] == "tick": now = w if ready and w is not None else R.random() < .5; p.add("checkbox", x[1], "leave" if w is None or w == now else "on" if w else "off", state=["on"] if now else []); continue
        now = w if ready and w is not None else R.randrange(len(x[2])); role = R.choice(["radio", "option"]); p.add("text", x[1]) if role == "radio" else p.add("field", x[1])
        for i, v in enumerate(x[2]): p.add(role, v, "on" if i == w and now != i else "leave", state=["on"] if now == i else [], new=role == "radio" and R.random() < .6)
    k = p.add("button", R.choice([P("Save", "حفظ"), P("Save all settings", "حفظ كل الإعدادات"), P("Apply", "تطبيق")])); left = [i for i in need if i != here and i not in done]; s = p.end(goal, at[left[0]] if left else k)
    return {**s, **({"past": "; ".join(past)} if past else {})}


YES = [(P("I confirm that the details are correct", "أؤكد صحة البيانات"), P("confirms the details", "ويؤكد صحة البيانات")), (P("I have read the conditions", "قرأت الشروط"), P("accepts the conditions", "ويوافق على الشروط")), (P("I am over 18 years old", "عمري فوق 18 سنة"), P("is of age", "وهو بالغ")),
       (P("Send the papers by post as well", "أرسلوا الأوراق بالبريد أيضًا"), P("would like the papers on paper too", "ويريد الأوراق مطبوعة أيضًا")), (P("I need a parking space", "أحتاج موقف سيارة"), P("comes by car and needs a place for it", "ويأتي بسيارته ويحتاج موقفًا"))]
ADS = [P("Send me offers and news", "أرسلوا لي العروض والأخبار"), P("Partners may write to me", "يمكن للشركاء مراسلتي"), P("Tell me about discounts", "أخبروني بالتخفيضات"), P("Subscribe to our letter", "الاشتراك في رسالتنا")]
CHOICE = [(P("Way of paying", "وسيلة الدفع"), [(P("Card", "بطاقة"), P("pays by card", "ويدفع بالبطاقة")), (P("Cash on delivery", "نقدًا عند الاستلام"), P("pays in cash", "ويدفع نقدًا")), (P("Invoice", "فاتورة"), P("pays when the bill comes", "ويدفع عند وصول الفاتورة"))]),
          (P("Are you a member?", "هل أنت عضو؟"), [(P("Yes", "نعم"), P("is a member", "وهو عضو")), (P("No", "لا"), P("is not a member", "وليس عضوًا"))]),
          (P("Do you have a car?", "هل لديك سيارة؟"), [(P("Yes", "نعم"), P("has a car", "وعنده سيارة")), (P("No", "لا"), P("has no car", "وليس عنده سيارة"))]),
          (P("When shall we call?", "متى نتصل؟"), [(P("In the morning", "صباحًا"), P("can be called in the morning", "ويمكن الاتصال به صباحًا")), (P("In the afternoon", "بعد الظهر"), P("can be called after noon", "ويمكن الاتصال به بعد الظهر")), (P("Never", "أبدًا"), P("does not want to be called", "ولا يريد أي اتصال"))]),
          (P("Which way do you travel?", "كيف تسافر؟"), [(P("By train", "بالقطار"), P("comes by train", "ويأتي بالقطار")), (P("By plane", "بالطائرة"), P("flies there", "ويأتي بالطائرة")), (P("On foot", "مشيًا"), P("walks", "ويأتي مشيًا"))]),
          (P("How will you take part?", "كيف ستشارك؟"), [(P("On the spot", "حضوريًا"), P("will be there in person", "وسيحضر بنفسه")), (P("Over the internet", "عن بُعد"), P("joins from home", "ويشارك من بيته"))])]
# what is told about a person in running words: the value is a part of the sentence, not what follows a colon
FACT = {"years": [P("has {} years of experience", "عنده خبرة {} سنوات"), P("has worked for {} years", "يعمل منذ {} سنوات")], "born": [P("was born on {}", "مولود في {}")], "phone": [P("can be reached at {}", "رقمه {}"), P("has the number {}", "جواله {}")], "mail": [P("reads mail at {}", "بريده {}")],
        "street": [P("lives at {}", "يسكن في {}")], "zip": [P("has the postal code {}", "رمزه البريدي {}")], "firm": [P("works for {}", "يعمل في {}")], "user": [P("wants to be called {}", "يريد الاسم {}")], "people": [P("comes with a group of {}", "يأتي مع مجموعة عددها {}")], "date": [P("comes on {}", "يأتي في {}")],
        "city": [P("is from {}", "من {}")], "land": [P("comes from the country {}", "من دولة {}")], "job": [P("works as {}", "مهنته {}")], "note": [P("adds this remark: \"{}\"", "ويضيف ملاحظة: \"{}\"")]}
AIM = [P("Sign up {}.", "سجّل {}."), P("Make an appointment for {}.", "احجز موعدًا لـ {}."), P("Fill this in for {}.", "عبّئ هذا عن {}."), P("Register {} for the course.", "سجّل {} في الدورة."), P("Order it for {}.", "اطلبه لـ {}.")]


def prose(R):
    """A form whose goal is told the way people talk: values inside sentences, consent in other words than on the page, and silence about what nobody asked for."""
    ar = R.random() < .35; ga = ar if R.random() < .7 else not ar; p, d = Page(R, ar), person(R); keys = R.sample([k for k in FACT if k in NAMES and k in d], R.randint(1, 5)); known = [k for k in keys if R.random() < .85]; at = {}
    he = R.choice(["He", "She"])
    if "street" in known and "city" in known and R.random() < .6: a = f"{d['full'][ga]}, {d['street'][ga]}, {d['city'][ga]}"; triple = True
    else: a = d["full"][ga]; triple = False
    goal = R.choice(AIM)[ga]; i = goal.index("{}"); goal = goal.replace("{}", a); at["full"] = (i, i + len(d["full"][ga]))
    if triple: at["street"] = (at["full"][1] + 2, at["full"][1] + 2 + len(d["street"][ga])); at["city"] = (at["street"][1] + 2, at["street"][1] + 2 + len(d["city"][ga]))
    asks = [(q, o, R.randrange(len(o)) if R.random() < .8 else None) for q, o in R.sample(CHOICE, R.randint(0, 2))]; ok = [(x, R.random() < .65) for x in R.sample(YES, R.randint(0, 2))]; ads = [(x, R.random() < .5) for x in R.sample(ADS, R.randint(0, 2))]
    say = [("k", k) for k in known if not (triple and k in ("street", "city"))] + [("o", o[w][1][ga]) for _, o, w in asks if w is not None] + [("y", x[1][ga]) for x, y in ok if y]; R.shuffle(say)
    while say:                                                                             # one to three facts share a sentence
        n = R.randint(1, 3); part, say = say[:n], say[n:]; goal += " " if ga else f" {he} "
        for j, (kind, x) in enumerate(part):
            if j: goal += (" and " if j == len(part) - 1 else ", ") if not ga else ("، ")
            if kind != "k" and ga and not j: x = x.removeprefix("و")
            if kind == "k": t = R.choice(FACT[x])[ga]; t = t.removeprefix("و") if ga and not j else t; u, v = t.split("{}"); goal += u; at[x] = (len(goal), len(goal) + len(d[x][ga])); goal += d[x][ga] + v
            else: goal += x
        goal += "."
    if any(y for _, y in ads): goal += R.choice([(" No advertising please.", " بدون إعلانات من فضلك."), (" They want no offers.", " ولا يريد أي عروض.")])[ga]   # the box is off already: nothing to do
    goal += R.choice([("", ""), (" Then send it.", " ثم أرسله."), (" Send it off.", " وأرسل الطلب.")])[ga]; full = P("Name", "الاسم"), P("Full name", "الاسم الكامل"), P("Who is it for?", "لمن هذا؟"), P("Name of the person", "اسم الشخص")
    top(p, R); rows = [("k", "full")] + [("k", k) for k in keys] + [("o", x) for x in asks] + [("y", x) for x in ok] + [("a", x) for x in ads]; done = R.random() < .3
    if R.random() < .5: tail = rows[1:]; R.shuffle(tail); rows = rows[:1] + tail
    for kind, x in rows:
        if kind == "k":
            name = R.choice(full if x == "full" else NAMES[x][0]); has = x in at
            if x in LISTS and R.random() < .6:
                o = R.sample(LISTS[x], R.randint(3, len(LISTS[x]))); o = o if d[x] in o or not has else o[1:] + [d[x]]; p.add("field", name, state=["filled"] if done and has else [])
                for v in o: p.add("option", v, "on" if v == d[x] and has and not done else "leave", state=["on"] if v == d[x] and has and done else [], new=False)
            else: p.add("field", name if not (done and has) else (f"{name[0]}: {d[x][ga]}", f"{name[1]}: {d[x][ga]}"), "write" if has and not done else "leave", at.get(x) if not done else None, ["filled"] if done and has else [])
        elif kind == "o":
            q, o, w = x; p.add("text", q)
            for i, (v, _) in enumerate(o): p.add("radio", v, "on" if i == w and not done else "leave", state=["on"] if i == w and done else [], new=R.random() < .5)
        elif kind == "y": p.add("checkbox", x[0][0], "on" if x[1] and not done else "leave", state=["on"] if x[1] and done else [])
        else: on = x[1] and not done and R.random() < .25; p.add("checkbox", x[0], "off" if on else "leave", state=["on"] if on else [])
    return p.end(goal, buttons(p, R))


KIND = [P("used", "مستعمل"), P("new", "جديد"), P("small", "صغير"), P("large", "كبير"), P("red", "أحمر"), P("blue", "أزرق"), P("wooden", "خشبي"), P("steel", "معدني")]
WARE = [P("Night Train", "قطار الليل"), P("Cooking for Two", "طبخ لشخصين"), P("Map of the North", "خريطة الشمال"), P("Tea pot", "إبريق شاي"), P("Wall clock", "ساعة حائط"), P("Bicycle bell", "جرس دراجة"), P("Rain coat", "معطف مطر"), P("Travel bag", "حقيبة سفر"), P("Chess board", "لوح شطرنج"), P("Garden chair", "كرسي حديقة")]
PUT = [P("Add to basket: {}", "أضف إلى السلة: {}"), P("Buy {}", "شراء {}"), P("Add {}", "إضافة {}"), P("Take {}", "أخذ {}")]
BAG = [P("Basket ({})", "السلة ({})"), P("Cart: {}", "العربة: {}"), P("Shopping bag ({})", "حقيبة التسوق ({})")]
OUT = [P("Go to checkout", "إتمام الشراء"), P("Checkout", "الدفع"), P("Continue to delivery", "متابعة إلى التوصيل"), P("Order now", "اطلب الآن")]


def cart(R):
    """Several things in one shop: what is still missing in the basket, then the way out. What lies in the basket already is not taken out again."""
    ar = R.random() < .3; ga = ar if R.random() < .7 else not ar; p, d = Page(R, ar), person(R); W = R.sample(WARE, R.randint(3, 6)); all_ = [(w, k) for w in W for k in R.sample(KIND, R.randint(1, 2))]; R.shuffle(all_); want = R.sample(all_, R.randint(1, min(4, len(all_))))
    title = lambda x, l: f"{x[0][l]}, {x[1][l]}"; form_ = lambda x: R.choice([f"{x[0][0]} ({x[1][0]})", f"the {x[1][0]} {x[0][0]}", f"one {x[0][0]}, {x[1][0]}"]) if not ga else f"{x[0][1]} {x[1][1]}"
    names = [form_(x) for x in want]; goal = R.choice([("Buy ", "اشترِ "), ("Order ", "اطلب "), ("Get ", "أحضر ")])[ga] + ((", ".join(names[:-1]) + (" and " if not ga else " و") if len(names) > 1 else "") + names[-1])
    goal += R.choice([(" and have it sent to ", " وأرسله إلى "), (". Deliver to ", ". التوصيل إلى ")])[ga]; goal += f"{d['full'][ga]}, {d['street'][ga]}, {d['city'][ga]}" + R.choice([(".", "."), (", and place the order.", "، وأكّد الطلب.")])[ga]
    put, bag, way, off = R.choice(PUT), R.choice(BAG), R.choice(OUT), R.choice([P("Remove {}", "حذف {}"), P("Delete {}", "مسح {}")]); n = R.randint(0, len(want)); order = list(want); R.shuffle(order) if R.random() < .3 else None; past = [f'pressed "{put[ar].format(title(x, ar))}"' for x in order[:n]]; out = lambda s: {**s, **({"past": "; ".join(past)} if past else {})}
    if n == len(want) and R.random() < .6:                                                 # the basket itself
        past.append(f'pressed "{bag[ar].format(n)}"'); p.add("text", P("Basket", "السلة"))
        for x in order: p.add("text", title(x, ar)); p.add("button", off[ar].format(title(x, ar)), new=False)
        k = [p.add("button", x, new=False) for x in R.choice([[P("Keep shopping", "متابعة التسوق"), way], [way]])]; return out(p.end(goal, k[-1]))
    if n == len(want) and R.random() < .6:                                                 # where it goes to
        past += [f'pressed "{bag[ar].format(n)}"', f'pressed "{way[ar]}"']; p.add("text", P("Delivery", "التوصيل")); done = R.random() < .3
        for key, names in (("full", [P("Name", "الاسم"), P("Full name", "الاسم الكامل")]), ("street", NAMES["street"][0]), ("city", NAMES["city"][0]), *R.sample([("phone", NAMES["phone"][0]), ("note", NAMES["note"][0])], R.randint(0, 1))):
            v, name, i = d[key][ga], R.choice(names), goal.rfind(d[key][ga]) if key in ("full", "street", "city") else -1
            if key == "city" and R.random() < .6:
                o = R.sample(CITY, 5); o = o if d["city"] in o else o[1:] + [d["city"]]; p.add("field", name, state=["filled"] * done)
                for x in o: p.add("option", x, "on" if x == d["city"] and not done else "leave", state=["on"] if x == d["city"] and done else [], new=False)
            else: p.add("field", (f"{name[0]}: {v}", f"{name[1]}: {v}") if done and i >= 0 else name, "write" if i >= 0 and not done else "leave", (i, i + len(v)) if i >= 0 and not done else None, ["filled"] if done and i >= 0 else [])
        if done: past += [f'wrote "{d["full"][ga]}" into "{("Name", "الاسم")[ar]}"']
        return out(p.end(goal, buttons(p, R, R.choice([P("Place order", "تأكيد الطلب"), P("Buy", "شراء"), P("Send the order", "إرسال الطلب")]))))
    top(p, R); b = p.add("button", bag[ar].format(n)); hit = None
    for x in all_:
        p.add("text", title(x, ar)); p.add("text", f"{R.randint(5, 200)} " + ("riyals", "ريال")[ar], new=False); k = p.add("button", put[ar].format(title(x, ar)), new=False)
        if n < len(want) and x is order[n]: hit = k
    return out(p.end(goal, b if n == len(want) else hit))


ABOUT = [(P("Heating in room {}", "التدفئة في الغرفة {}"), P("the heating", "التدفئة")), (P("Trip to the lake", "رحلة إلى البحيرة"), P("the trip", "الرحلة")), (P("Your bill no. {}", "فاتورتك رقم {}"), P("the bill", "الفاتورة")), (P("Meeting moved to {} o'clock", "تأجيل الاجتماع إلى الساعة {}"), P("the meeting", "الاجتماع")), (P("Key lost", "ضاع المفتاح"), P("the lost key", "المفتاح الضائع")),
         (P("You win {} million!!!", "ربحت {} مليون!!!"), P("the million he is said to have won", "المليون المزعوم")), (P("Bus times from Monday", "مواعيد الباص من الاثنين"), P("the bus", "الباص")), (P("Recipe for the cake", "وصفة الكعكة"), P("the recipe", "الوصفة")), (P("Broken window", "نافذة مكسورة"), P("the window", "النافذة")), (P("Order {} was sent", "أُرسل الطلب {}"), P("the order", "الطلب"))]
WHO = [P("City Museum", "متحف المدينة"), P("Dr. Lind", "د. ليند"), P("Blue Bank", "البنك الأزرق"), P("Sports club", "النادي الرياضي"), P("Mega Sale", "تخفيضات كبرى")]
DO = [(P("Archive", "أرشفة"), P("archive {}", "أرشف {}"), 1), (P("Report spam", "إبلاغ عن مزعج"), P("report {} as spam", "بلّغ عن {} كمزعج"), 1), (P("Star", "نجمة"), P("star {}", "ضع نجمة على {}"), 0), (P("Close", "إغلاق"), P("close {}", "أغلق {}"), 1), (P("Pin", "تثبيت"), P("pin {}", "ثبّت {}"), 0), (P("Mark as done", "تعليم كمنجز"), P("set {} to done", "اجعل {} منجزة"), 1), (P("Mute", "كتم"), P("mute {}", "اكتم {}"), 0)]


def post(R):
    """A list of messages or requests and several things to do with them, each called by its sender or by what it is about, in any order."""
    ar = R.random() < .3; ga = ar if R.random() < .7 else not ar; p = Page(R, ar); who = [(f"{a[0]} {b[0]}", f"{a[1]} {b[1]}") for a, b in zip(R.sample(FIRST, 5), R.sample(LAST, 5))] + WHO; R.shuffle(who); no = R.randint(2, 99); T = [((t[0].format(no), t[1].format(no)), s, w) for (t, s), w in zip(R.sample(ABOUT, R.randint(3, 7)), who)]
    word = R.choice([P("message", "رسالة"), P("message", "رسالة"), P("request", "طلب")]); call = lambda t: R.choice([f"the {word[0]} of {t[2][0]}", f"the one from {t[2][0]}", f"the {word[0]} about {t[1][0]}", f"the one about {t[1][0]}"]) if not ga else R.choice([f"{word[1]} {t[2][1]}", f"{word[1]} {t[1][1]}"])
    jobs = [(t, R.choice(DO)) for t in R.sample(T, R.randint(1, min(4, len(T))))]; say = [x[1][ga].format(call(t)) for t, x in jobs]; goal = R.choice([("", ""), ("Please ", "لو سمحت "), ("In the list: ", "في القائمة: ")])[ga] + ", ".join(say[:-1]) + ((", and " if not ga else "، و") if len(say) > 1 else "") + say[-1] + "."
    n = R.randint(0, len(jobs)); word_ = R.choice([P("Open: ", "فتح: "), P("", "")]); title = lambda t: word_[ar] + t[0][ar]; past = []; gone, star = [], []
    for t, x in jobs[:n]: past += [f'pressed "{title(t)}"', f'pressed "{x[0][ar]}"']; (gone if x[2] else star).append(t)
    out = lambda s: {**s, **({"past": "; ".join(past)} if past else {})}
    if n == len(jobs) or R.random() < .5:
        p.add("text", P("Inbox", "الوارد") if word[0] == "message" else P("Open items", "الأعمال المفتوحة")); hit = None; role = R.choice(["button", "link"])
        for t in T:
            if t in gone: continue
            k = p.add(role, title(t)); p.add("text", t[2], new=False)
            if t in star: p.add("text", "★", new=False)
            if n < len(jobs) and t is jobs[n][0]: hit = k
        return out(p.end(goal, "reached" if n == len(jobs) else hit))
    t, x = jobs[n]; past.append(f'pressed "{title(t)}"'); p.add("text", t[0]); p.add("text", (f"From: {t[2][0]}", f"من: {t[2][1]}")); p.add("text", R.choice(SAY)); hit = None
    b = [P("Back", "رجوع"), P("Reply", "رد"), x[0], *(y[0] for y in R.sample([y for y in DO if y is not x], 3))]; R.shuffle(b)
    for i, y in enumerate(b):
        k = p.add("button", y, new=i % 3 == 0)
        if y is x[0]: hit = k
    return out(p.end(goal, hit))


def make(seed, bank=()):
    """One screen, the same for the same seed."""
    R = random.Random(seed); k = R.choices([form, quiz, shop, pages, keep, end, mail, tabs, prose, cart, post], [16, 10 if bank else 0, 6, 6, 5, 8, 8, 12, 24, 14, 14])[0]
    return {**(k(R, bank) if k is quiz else k(R)), "kind": k.__name__}
