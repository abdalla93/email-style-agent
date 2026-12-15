"""Generate a 100% synthetic Sent-Items corpus for the v1 device proof (not committed)."""
from __future__ import annotations

import email.message
import email.policy
import email.utils
import shutil
from datetime import datetime, timedelta
from pathlib import Path

ROOT = Path(__file__).resolve().parent
SRC = ROOT / "corpus_source"
SENT = SRC / "Sent Items"

EN_RECIPIENTS = [
    ("Nadia Kamel", "nadia.kamel@example.com"),
    ("Omar Hassan", "omar.hassan@example.net"),
    ("Sara Adel", "sara.adel@example.org"),
    ("Youssef Tarek", "youssef.tarek@example.com"),
    ("Layla Mostafa", "layla.mostafa@example.net"),
]
AR_RECIPIENTS = [
    ("نادية كامل", "nadia.kamel@example.com"),
    ("عمر حسن", "omar.hassan@example.net"),
    ("سارة عادل", "sara.adel@example.org"),
    ("يوسف طارق", "youssef.tarek@example.com"),
    ("ليلى مصطفى", "layla.mostafa@example.net"),
]

EN_TYPE_BODIES = {
    "payment": [
        "Please find the invoice for {amount} attached. The payment is due on {date}. Let me know if you need a receipt or a copy of the bank transfer details.",
        "I am following up on invoice {amount} for the design work delivered last month. Could you confirm the payment schedule and let me know when the transfer will be sent?",
        "Thank you for the quick payment of {amount}. I have marked the invoice as settled and attached the receipt for your records. Please keep a copy for your billing team and let me know if you need anything else for the audit.",
    ],
    "scheduling": [
        "Could we schedule a short meeting next week to review the project plan? I am available on Tuesday morning or Wednesday afternoon. Please share a time slot that works for you.",
        "I would like to reschedule our call to {date}. The original time no longer works because of a conflicting appointment. Let me know if the new slot is available on your calendar.",
        "Let us set up the quarterly review meeting for {date}. I suggest we cover the budget, the delivery timeline, and the open items from the last call. Please send the calendar invite and feel free to add any topics you want to discuss with the team.",
    ],
    "follow_up": [
        "I am following up on the status update I requested last week. Could you share any progress on the remaining items? A short reply is enough.",
        "Just checking in for an update on the proposal review. Have you had a chance to look at the attached draft? Let me know if anything is missing.",
        "I wanted to follow up on the open action items from our last conversation. The team is waiting for the final status update before we can confirm the next milestone, so please share where things stand and whether any blockers remain on your side. We can then plan the next steps together.",
    ],
    "request": [
        "Please review the attached summary and send your comments by {date}. Could you also confirm the final list of attendees?",
        "Could you kindly provide the signed copy of the agreement? I need it for our records, and please share the reference number once it is ready.",
        "I am writing to request the updated requirements document for the next phase of the project. Please include the acceptance criteria, the delivery dates, and the names of the people who will review the output. Once I receive the file I will share it with the team and we can approve the plan together.",
    ],
    "acknowledgement": [
        "Thank you for sending the documents so quickly. I appreciate your help and will review them today.",
        "Thanks for your support on the delivery this week. Everything looks good on our side and the client is happy.",
        "Many thanks for your patience and for clarifying the details in our last call. I really appreciate the time you and your team spent on this request, and I am glad we could close the remaining questions. Please pass my thanks to everyone involved.",
    ],
    "general": [
        "I hope you are having a good week. I wanted to share a quick note about the office schedule for next month. The team will work remotely on Fridays and the main line will remain open as usual.",
        "It was great speaking with you yesterday. I enjoyed hearing about the new project and I look forward to working together over the coming months.",
        "Here is a short update on the plans for the coming month. The office will be closed for the holiday, the support team will cover urgent requests remotely, and the regular schedule will resume afterwards. Let me know if you have any questions about these arrangements or need anything from me before then.",
    ],
}
EN_GREETINGS = ["Hi {name},", "Hello {name},", "Dear {name},"]
EN_SIGNOFFS = ["Best,\nMira", "Thanks,\nMira", "Regards,\nMira"]

AR_TYPE_BODIES = {
    "payment": [
        "أرفق لكم الفاتورة بمبلغ {amount} والمستحق سدادها في {date}. يرجى تأكيد موعد التحويل وإرسال إيصال الدفع بعد إتمام العملية.",
        "أتابع معكم بخصوص فاتورة {amount} عن الأعمال المنجزة خلال الشهر الماضي. هل يمكنكم تأكيد موعد السداد وإفادتي بأي مستندات مطلوبة؟",
    ],
    "scheduling": [
        "هل يمكننا تحديد موعد اجتماع قصير الأسبوع القادم لمناقشة خطة العمل؟ أنا متاح يوم الثلاثاء صباحاً أو الأربعاء بعد الظهر، يرجى مشاركة الوقت المناسب لكم.",
        "أود إعادة جدولة المكالمة إلى {date} بسبب تعارض في المواعيد. يرجى تأكيد إمكانية الحضور في الموعد الجديد وإرسال دعوة على التقويم.",
    ],
    "follow_up": [
        "أتابع معكم بخصوص التحديث المطلوب الأسبوع الماضي. هل هناك أي تقدم في البنود المتبقية؟ يكفي رد قصير.",
        "أود الاطمئنان على حالة المراجعة النهائية للعرض. هل تمكنتم من الاطلاع على المسودة المرفقة؟ يرجى إفادتي بأي ملاحظات.",
    ],
    "request": [
        "يرجى مراجعة الملخص المرفق وإرسال ملاحظاتكم قبل {date}. كما أرجو تأكيد قائمة الحضور النهائية للاجتماع.",
        "أرجو تزويدنا بنسخة موقعة من الاتفاقية مع رقم المرجع. نحتاجها لملفاتنا الداخلية وسنقوم بمشاركتها مع الفريق المختص.",
    ],
    "acknowledgement": [
        "شكراً جزيلاً على إرسال المستندات بهذه السرعة. أقدر مساعدتكم وسأراجعها اليوم مع الفريق.",
        "شكراً لدعمكم خلال التسليم هذا الأسبوع. كل شيء يبدو جيداً من جانبنا والعميل راضٍ عن النتيجة.",
    ],
    "general": [
        "أتمنى أن تكونوا بخير. أشارككم ملاحظة سريعة حول جدول العمل للشهر القادم. سيعمل الفريق عن بعد يوم الجمعة وسيبقى الخط الرئيسي متاحاً كالمعتاد.",
        "كان من الرائع التحدث معكم أمس. سعدت بالتعرف على المشروع الجديد وأتطلع للعمل معكم خلال الأشهر القادمة.",
    ],
}
AR_GREETINGS = ["مرحباً {name}،", "أهلاً {name}،", "عزيزي {name}،"]
AR_SIGNOFFS = ["مع تحياتي،\nميرا", "شكراً،\nميرا", "أطيب التحيات،\nميرا"]

AMOUNTS = ["$1,250", "$3,400", "$780", "$12,500", "$420"]
DATES = ["15 March 2026", "22 April 2026", "3 May 2026", "18 June 2026", "9 July 2026"]


def build_message(sender: str, recipient: str, subject: str, date: datetime, mid: str, body: str) -> bytes:
    msg = email.message.EmailMessage(policy=email.policy.SMTP.clone(linesep="\r\n"))
    msg["From"] = sender
    msg["To"] = recipient
    msg["Date"] = email.utils.format_datetime(date)
    msg["Message-ID"] = mid
    msg["Subject"] = subject
    msg.set_content(body, subtype="plain", charset="utf-8", cte="8bit")
    return msg.as_bytes()


def main() -> None:
    if SRC.exists():
        shutil.rmtree(SRC)
    SENT.mkdir(parents=True)
    index = 0
    base = datetime(2025, 1, 8, 9, 0, 0)
    for language, bodies, greetings, signoffs, recipients in (
        ("en", EN_TYPE_BODIES, EN_GREETINGS, EN_SIGNOFFS, EN_RECIPIENTS),
        ("ar", AR_TYPE_BODIES, AR_GREETINGS, AR_SIGNOFFS, AR_RECIPIENTS),
    ):
        per_type = 10 if language == "en" else 5
        for type_name, variants in bodies.items():
            for n in range(per_type):
                index += 1
                variant_i = n % len(variants)
                name, address = recipients[(n + index) % len(recipients)]
                greeting = greetings[n % len(greetings)].format(name=name)
                signoff = signoffs[n % len(signoffs)]
                text = variants[variant_i].format(
                    amount=AMOUNTS[(index) % len(AMOUNTS)],
                    date=DATES[(index) % len(DATES)],
                )
                body = f"{greeting}\r\n\r\n{text}\r\n\r\n{signoff}\r\n"
                date = base + timedelta(days=index * 7, hours=(index % 5))
                if language == "en":
                    sender = "Mira Hanna <mira@example.com>"
                    subject = f"{type_name.replace('_', ' ').title()} note {n + 1}"
                else:
                    sender = "ميرا حنا <mira.ar@example.org>"
                    subject = f"ملاحظة {type_name} {n + 1}"
                raw = build_message(
                    sender,
                    f"{name} <{address}>",
                    subject,
                    date,
                    f"<corpus-{index:04d}@example.com>",
                    body,
                )
                (SENT / f"msg-{index:04d}.eml").write_bytes(raw)
    # One Inbox message to prove non-Sent folders are never imported.
    inbox = SRC / "Inbox"
    inbox.mkdir()
    raw = build_message(
        "Nadia Kamel <nadia.kamel@example.com>",
        "Mira Hanna <mira@example.com>",
        "Synthetic inbox sample",
        base,
        "<corpus-inbox-0001@example.com>",
        "Hello Mira,\r\n\r\nThis is a synthetic inbox message used only to verify that non-Sent folders are not imported.\r\n\r\nBest,\r\nNadia\r\n",
    )
    (inbox / "inbox-0001.eml").write_bytes(raw)
    print(f"wrote {index} sent messages under {SRC}")


if __name__ == "__main__":
    main()
