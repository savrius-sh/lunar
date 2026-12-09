import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// Phone → code → (2FA password). Which step is shown follows client.authState.
// At the password step "Forgot password?" mails a code to the recovery address;
// the code and a new password then log in (`recovery`: "", "code", "new").
Item {
    id: page

    required property var client
    required property var theme

    readonly property string step: client.authState
    // The first screen offers both ways at once: scan the QR code or type the number.
    readonly property bool firstScreen: step === "phone" || step === "qr"
    readonly property bool showQr: step === "qr"
    readonly property bool asksInput: firstScreen || step === "code" || step === "password" || step === "email" || step === "emailcode"
    readonly property var emailCodeInfo: client.emailCodeInfo !== "" ? JSON.parse(client.emailCodeInfo) : ({ email: "", length: 0 })
    readonly property var passwordInfo: client.passwordInfo !== "" ? JSON.parse(client.passwordInfo) : ({ hint: "", recoveryEmail: "" })
    property string recovery: ""
    property string recoveryCode: ""
    // Where the recovery code went (a pattern like a***@g***.com).
    property string recoveryEmail: ""
    // "Forgot password?" on an account without a recovery address.
    property bool noRecovery: false

    // Calling code the phone field starts with: TDLib's guess by IP, else the
    // system locale's country (uk_UA → 380).
    readonly property string countryCode: client.callingCode !== "" ? client.callingCode : localeCode
    readonly property string localeCode: {
        const codes = {
            UA: "380", PL: "48", DE: "49", CZ: "420", SK: "421", MD: "373", RO: "40", HU: "36",
            LT: "370", LV: "371", EE: "372", GB: "44", IE: "353", FR: "33", IT: "39", ES: "34",
            PT: "351", NL: "31", BE: "32", AT: "43", CH: "41", DK: "45", SE: "46", NO: "47",
            FI: "358", BG: "359", GE: "995", TR: "90", IL: "972", US: "1", CA: "1"
        };
        const region = Qt.locale().name.split("_")[1] || "";
        return codes[region] || "380";
    }

    // "+380 67 123-45-67", "380671234567", "0671234567" → "+380671234567".
    function normalizePhone(text) {
        let number = text.replace(/[^\d+]/g, "");
        if (number.startsWith("+"))
            return "+" + number.slice(1).replace(/\+/g, "");
        if (number.startsWith("00"))
            return "+" + number.slice(2);
        // Local format: the trunk 0 gives way to the country code (0XX… → +380 XX…).
        if (number.startsWith("0"))
            return "+" + countryCode + number.slice(1);
        return "+" + number;
    }

    function submit() {
        if (field.text.length === 0 || client.busy)
            return;
        if (firstScreen)
            client.sendPhone(normalizePhone(field.text));
        else if (step === "code")
            client.sendCode(field.text);
        else if (step === "email")
            client.sendEmail(field.text);
        else if (step === "emailcode")
            client.sendEmailCode(field.text);
        else if (step === "password" && recovery === "")
            client.sendPassword(field.text);
        else if (recovery === "code") {
            recoveryCode = field.text.trim();
            recovery = "new";
            field.text = "";
        } else if (recovery === "new")
            client.recoverPassword(recoveryCode, field.text, hintField.text);
    }
    function forgotPassword() {
        if (passwordInfo.recoveryEmail === "")
            noRecovery = true;
        else
            client.requestPasswordRecovery();
    }

    Connections {
        target: page.client
        function onRecoveryCodeSent(email) {
            page.recoveryEmail = email !== "" ? email : page.passwordInfo.recoveryEmail;
            page.recovery = "code";
            field.text = "";
            field.forceActiveFocus();
        }
    }

    // The phone step always gets a QR code next to the field. Code and password
    // start empty; the number survives the client restart that leaving QR login
    // takes (a "starting" step in between).
    // (Uses `step` directly: `firstScreen` may not be re-evaluated yet here.)
    onStepChanged: {
        recovery = "";
        noRecovery = false;
        if (step === "phone")
            client.requestQr();
        if (step === "code" || step === "password" || step === "email" || step === "emailcode")
            field.text = "";
        else if ((step === "phone" || step === "qr") && field.text === "")
            field.text = "+" + countryCode + " ";
    }

    // A better guess replaces the prefilled code while nothing else was typed.
    onCountryCodeChanged: {
        if (firstScreen && /^\+\d* ?$/.test(field.text))
            field.text = "+" + countryCode + " ";
    }

    ColumnLayout {
        anchors.centerIn: parent
        width: Math.min(parent.width - 64, 320)
        spacing: 14

        Icon {
            Layout.alignment: Qt.AlignHCenter
            visible: !page.firstScreen
            Layout.preferredWidth: 48
            Layout.preferredHeight: 48
            name: "moon"
            color: page.theme.accent
            strokeWidth: 1.4
        }

        // QR code drawn module by module; a light quiet zone keeps it scannable on the dark theme.
        Rectangle {
            Layout.alignment: Qt.AlignHCenter
            visible: page.firstScreen
            width: 212
            height: 212
            radius: 16
            color: "#ffffff"   // QR codes need a light quiet zone, whatever the theme

            Canvas {
                id: qr

                readonly property string modules: page.client.qrCode
                readonly property int side: Math.round(Math.sqrt(modules.length))

                anchors.centerIn: parent
                width: 184
                height: 184
                visible: page.showQr
                onModulesChanged: requestPaint()

                onPaint: {
                    const ctx = getContext("2d");
                    ctx.reset();
                    if (side === 0)
                        return;
                    const cell = width / side;
                    ctx.fillStyle = "#05050f";
                    for (let y = 0; y < side; ++y)
                        for (let x = 0; x < side; ++x)
                            if (modules.charCodeAt(y * side + x) === 49) // '1'
                                ctx.fillRect(Math.floor(x * cell), Math.floor(y * cell),
                                             Math.ceil(cell), Math.ceil(cell));
                }
            }

            // Until TDLib sends the link, or after QR login was left for the phone number.
            Text {
                anchors.centerIn: parent
                width: parent.width - 32
                visible: !page.showQr
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                color: "#4b4775"
                font.pixelSize: 14
                text: page.client.busy || page.step === "phone" && page.client.errorText === ""
                      ? qsTr("Loading QR code…") : qsTr("Show QR code")
            }
            MouseArea {
                anchors.fill: parent
                enabled: !page.showQr && !page.client.busy
                cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                onClicked: page.client.requestQr()
            }
        }
        Text {
            Layout.alignment: Qt.AlignHCenter
            color: page.theme.fg
            font.pixelSize: 22
            font.weight: Font.DemiBold
            text: {
                switch (page.step) {
                case "phone":
                case "qr": return qsTr("Log in to Telegram");
                case "code": return qsTr("Confirmation code");
                case "email": return qsTr("Email address");
                case "emailcode": return qsTr("Email code");
                case "password": return page.recovery === "code" ? qsTr("Password recovery")
                                      : page.recovery === "new" ? qsTr("New password") : qsTr("Cloud password");
                case "signup": return qsTr("No account for this number");
                case "unsupported": return qsTr("This login method is not supported yet");
                case "nokeys": return qsTr("No API keys");
                case "closed": return qsTr("Session closed");
                default: return qsTr("Connecting…");
                }
            }
        }
        Text {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            color: page.theme.muted
            font.pixelSize: 13
            wrapMode: Text.WordWrap
            visible: text !== ""
            text: {
                switch (page.step) {
                case "phone":
                case "qr": return qsTr("Scan the code in Telegram on your phone: Settings → Devices → Link Desktop Device. Or enter your phone number.");
                case "code": return qsTr("Telegram sent the code to the app or by SMS");
                case "email": return qsTr("Telegram will send login codes for this account to this address");
                case "emailcode": return qsTr("Enter the code Telegram sent to %1").arg(page.emailCodeInfo.email);
                case "signup": return qsTr("Create the account in an official Telegram app, then log in here.");
                case "password":
                    if (page.recovery === "code")
                        return qsTr("Enter the code Telegram sent to %1").arg(page.recoveryEmail);
                    if (page.recovery === "new")
                        return qsTr("Choose a new cloud password. Leave it empty to turn two-step verification off.");
                    return page.passwordInfo.hint !== "" ? qsTr("Two-step verification is on. Hint: %1").arg(page.passwordInfo.hint)
                                                          : qsTr("Two-step verification is on");
                case "nokeys": return qsTr("This build has no api_id/api_hash. Put them into api.env and rebuild, or set LUNAR_API_ID and LUNAR_API_HASH (from my.telegram.org).");
                default: return "";
                }
            }
        }

        TextField {
            id: field

            Layout.fillWidth: true
            Layout.topMargin: 8
            visible: page.asksInput
            enabled: !page.client.busy
            focus: true
            color: page.theme.fg
            placeholderTextColor: page.theme.muted
            font.pixelSize: 16
            leftPadding: 16
            rightPadding: 16
            topPadding: 12
            bottomPadding: 12
            echoMode: page.step === "password" && page.recovery !== "code" ? TextInput.Password : TextInput.Normal
            inputMethodHints: page.firstScreen ? Qt.ImhDialableCharactersOnly
                            : page.step === "code" || page.step === "emailcode" ? Qt.ImhDigitsOnly
                            : page.step === "email" ? Qt.ImhEmailCharactersOnly : Qt.ImhNone
            placeholderText: page.firstScreen ? "+380 00 000 0000"
                           : page.step === "code" || page.step === "emailcode" || page.recovery === "code" ? "12345"
                           : page.step === "email" ? "name@example.com"
                           : page.recovery === "new" ? qsTr("New password") : qsTr("Password")

            background: Rectangle {
                radius: 12
                color: page.theme.surface
                border.width: 1
                border.color: field.activeFocus ? page.theme.accent : "transparent"
            }

            onAccepted: page.submit()

            // Typing a number without "+" adds it; a local 0XX… gets the country code.
            onTextEdited: {
                if (!page.firstScreen || text.length === 0 || text[0] === "+")
                    return;
                if (text[0] === "0")
                    text = "+" + page.countryCode + " " + text.slice(1);
                else if (/\d/.test(text[0]))
                    text = "+" + text;
            }
        }

        // A hint for the new password, shown with it.
        TextField {
            id: hintField

            Layout.fillWidth: true
            visible: page.recovery === "new"
            enabled: !page.client.busy
            color: page.theme.fg
            placeholderTextColor: page.theme.muted
            placeholderText: qsTr("Hint (optional)")
            font.pixelSize: 16
            leftPadding: 16
            rightPadding: 16
            topPadding: 12
            bottomPadding: 12
            background: Rectangle {
                radius: 12
                color: page.theme.surface
                border.width: 1
                border.color: hintField.activeFocus ? page.theme.accent : "transparent"
            }
            onAccepted: page.submit()
        }

        Button {
            id: next

            Layout.fillWidth: true
            visible: page.asksInput
            // An empty new password is allowed: it turns two-step verification off.
            enabled: (field.text.length > 0 || page.recovery === "new") && !page.client.busy
            text: page.client.busy ? qsTr("Please wait…") : qsTr("Next")

            contentItem: Text {
                text: next.text
                color: page.theme.accentText
                font.pixelSize: 15
                font.weight: Font.DemiBold
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
            }
            background: Rectangle {
                implicitHeight: 46
                radius: 12
                color: page.theme.accent
                opacity: next.enabled ? (next.down ? 0.8 : 1) : 0.4
            }

            onClicked: page.submit()
        }

        Text {
            Layout.alignment: Qt.AlignHCenter
            visible: page.step === "password" && !page.client.busy
            color: page.theme.accent
            font.pixelSize: 14
            text: page.recovery === "" ? qsTr("Forgot password?") : qsTr("Back to password")

            MouseArea {
                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                onClicked: {
                    if (page.recovery === "")
                        page.forgotPassword();
                    else {
                        page.recovery = "";
                        field.text = "";
                    }
                }
            }
        }
        // No account for the number: start over with another one.
        Text {
            Layout.alignment: Qt.AlignHCenter
            visible: page.step === "signup"
            color: page.theme.accent
            font.pixelSize: 14
            text: qsTr("Use another number")

            MouseArea {
                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                onClicked: page.client.logOut()
            }
        }
        Text {
            Layout.fillWidth: true
            visible: page.noRecovery && page.recovery === ""
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            color: page.theme.muted
            font.pixelSize: 13
            text: qsTr("This account has no recovery email, so the password cannot be recovered here. If you are logged in on another device, you can change it there in Settings → Privacy and Security → Two-Step Verification.")
        }

        BusyIndicator {
            Layout.alignment: Qt.AlignHCenter
            running: !page.asksInput && page.step === "starting" && page.client.errorText === ""
            visible: running
        }

        Text {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            color: page.theme.danger
            font.pixelSize: 13
            wrapMode: Text.WordWrap
            text: page.theme.errorMessage(page.client.errorText)
            visible: text !== ""
        }
    }
}
