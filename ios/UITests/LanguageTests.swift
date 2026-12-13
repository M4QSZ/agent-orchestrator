import XCTest

// Run on a fresh simulator. No account, PC, microphone, or network is required.
final class LanguageTests: XCTestCase {
    @MainActor func testLanguageAndPaletteSurviveRelaunch() throws {
        continueAfterFailure = false
        let app = XCUIApplication(bundleIdentifier: "com.cockpit.qa.client")
        app.launchArguments = ["-AppleLanguages", "(es)", "-AppleLocale", "es_ES"]
        func button(_ label: String) -> XCUIElement {
            app.buttons.matching(NSPredicate(format: "label CONTAINS[c] %@", label)).firstMatch
        }
        func tap(_ label: String) {
            let element = button(label)
            XCTAssertTrue(element.waitForExistence(timeout: 6), app.debugDescription)
            if !element.isHittable { app.swipeUp() }
            element.tap()
        }
        func capture(_ name: String) {
            let image = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
            image.name = name
            image.lifetime = .keepAlways
            add(image)
        }
        app.launch()
        XCTAssertTrue(button("Apariencia").waitForExistence(timeout: 10), app.debugDescription)
        capture("WelcomeES")
        if #available(iOS 17.0, *) { try app.performAccessibilityAudit(for: .all) }
        tap("Apariencia")
        tap("English")
        XCTAssertTrue(button("Match Cockpit Desktop").waitForExistence(timeout: 4), app.debugDescription)
        capture("AppearanceEN")
        tap(button("Collection").exists ? "Collection" : "Suite")
        tap("Alba")
        tap("Luna")
        XCTAssertTrue(button("Appearance").waitForExistence(timeout: 5), app.debugDescription)
        app.terminate()
        app.launch()
        XCTAssertTrue(button("Appearance").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(button("Luna").exists, app.debugDescription)
        XCTAssertFalse(button("Apariencia").exists)
        capture("WelcomeEN")
        if #available(iOS 17.0, *) { try app.performAccessibilityAudit(for: .all) }
        tap("Code")
        XCTAssertTrue(app.staticTexts["Device address"].waitForExistence(timeout: 4))
        tap("Pair")
        XCTAssertTrue(app.staticTexts.containing(NSPredicate(format: "label BEGINSWITH 'Enter a local IP'")).firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        capture("ValidationEN")
        tap("Close")
        tap("Appearance")
        tap("Español")
        tap("Cerrar")
        app.terminate()
        app.launch()
        XCTAssertTrue(button("Apariencia").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(button("Luna").exists)
        tap("Código")
        tap("Emparejar")
        XCTAssertTrue(app.staticTexts.containing(NSPredicate(format: "label BEGINSWITH 'Usa una dirección'")).firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        capture("ValidationES")
    }
}
