Feature: Browse a folder
  Someone looks through a folder and sees what each file holds without opening it.

  Background:
    Given a folder with "docs/, .env, notes.md, table.md"

  Scenario: The key bar is always on screen
    Then the screen shows "q quit"
    And the screen shows "? help"

  Scenario: Moving down the list previews the next file
    When I press "j"
    Then the selected entry is "notes.md"
    And the screen shows "Shopping"
    And the screen shows "• milk"

  Scenario: Hidden files show on request
    Then the screen does not show ".env"
    When I press "."
    Then the screen shows ".env"

  Scenario: Filter the folder by name
    When I press "/"
    And I press "t"
    And I press "a"
    Then the selected entry is "table.md"
    And the screen does not show "notes.md"
    When I press "Esc"
    Then the screen shows "notes.md"
