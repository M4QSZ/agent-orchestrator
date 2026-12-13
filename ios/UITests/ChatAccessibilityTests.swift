import XCTest

final class ChatAccessibilityTests: XCTestCase {
    @MainActor func testConnectedChatAndDrawer() throws {
        continueAfterFailure = false
        let app = XCUIApplication(bundleIdentifier: "com.cockpit.qa.client")
        for english in [false, true] {
            func label(_ en: String, _ es: String) -> String { english ? en : es }
            func button(_ en: String, _ es: String) -> XCUIElement {
                app.buttons[label(en, es)]
            }
            func checkControls(_ name: String) throws {
                let capture = XCTAttachment(screenshot: app.screenshot())
                capture.name = name + label("EN", "ES")
                capture.lifetime = .keepAlways
                add(capture)
                if #available(iOS 17.0, *) {
                    try app.performAccessibilityAudit(for: .all)
                }
            }
            app.launchArguments = ["-fixture-chat", "-mobile_ui_language", label("en", "es")]
            app.launch()
            let menu = button("Open menu", "Abrir menú")
            XCTAssertTrue(menu.waitForExistence(timeout: 10), app.debugDescription)
            XCTAssertTrue(button("Start Live Voice", "Iniciar Voz en Vivo").exists, app.debugDescription)
            XCTAssertTrue(button("Dictate", "Dictar por voz").exists)
            try checkControls("Idle")
            menu.tap()
            let expand = button("Expand sidebar", "Ampliar barra lateral")
            XCTAssertTrue(expand.waitForExistence(timeout: 5), app.debugDescription)
            // XCTest can still enumerate the obscured subtree through automation.
            // Check that it is inert, including for keyboard and switch activation.
            let drawer = app.alerts.containing(.button, identifier: label("Expand sidebar", "Ampliar barra lateral")).firstMatch
            XCTAssertTrue(drawer.exists, app.debugDescription)
            XCTAssertFalse(app.buttons["Prueba QA"].exists, app.debugDescription)
            for behind in [menu, button("Dictate", "Dictar por voz"), button("Start Live Voice", "Iniciar Voz en Vivo")] {
                if behind.exists { XCTAssertFalse(behind.isEnabled, app.debugDescription) }
            }
            XCTAssertTrue(button("New chat", "Nuevo chat").isHittable)
            try checkControls("Drawer")
            expand.tap()
            button("Close sidebar", "Cerrar cajón").tap()
            XCTAssertTrue(menu.waitForExistence(timeout: 5))
            XCTAssertTrue(menu.isEnabled && menu.isHittable)
            XCTAssertTrue(app.buttons["Prueba QA"].waitForExistence(timeout: 3))
            app.terminate()

            app.launchArguments.append("-fixture-running")
            app.launch()
            XCTAssertTrue(button("Stop turn", "Detener turno").waitForExistence(timeout: 10), app.debugDescription)
            let field = app.descendants(matching: .any)[label("Message", "Mensaje")]
            XCTAssertTrue(field.exists, app.debugDescription)
            field.tap()
            field.typeText("QA")
            XCTAssertTrue(button("Guide the running agent", "Guiar al agente en ejecución").waitForExistence(timeout: 4))
            XCTAssertTrue(button("Queue message", "Poner mensaje en fila").exists)
            // The drawer must dismiss typing without losing the draft.
            menu.tap()
            XCTAssertTrue(expand.waitForExistence(timeout: 5))
            XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4))
            expand.tap()
            button("Close sidebar", "Cerrar cajón").tap()
            let queue = button("Queue message", "Poner mensaje en fila")
            XCTAssertTrue(queue.waitForExistence(timeout: 5))
            XCTAssertTrue(queue.isEnabled && queue.isHittable)
            XCTAssertEqual(field.value as? String, "QA")
            app.terminate()

            // Audit the same draft without opening iOS's prediction bar.
            // Do not filter findings from the app or skip any audit category.
            app.launchArguments.append("-fixture-draft")
            app.launch()
            XCTAssertTrue(queue.waitForExistence(timeout: 10), app.debugDescription)
            XCTAssertTrue(button("Guide the running agent", "Guiar al agente en ejecución").isEnabled)
            XCTAssertEqual(field.value as? String, "QA")
            XCTAssertFalse(app.keyboards.firstMatch.exists)
            try checkControls("Queue")
            app.terminate()
        }
    }
}
