What we build {{ membership.signed_up_month | leave_out }}

# Boats for {{ contact.first_name | default("you") }}

## Three kinds

- **Small** ones, for the lake
- *Large* ones, for the sea
- {% if membership.role %}One for a {{ membership.role }}{% else %}One for everybody{% endif %}

1. Choose a boat
2. Come to the hall

> It never leaked. Not once.

{% if not membership.role %}
## Nothing chosen yet

[See all boats](https://boats.example.com/all)
{% endif %}

{% if membership.from_app is yes %}
- Your list is in the app
{% endif %}

***

A star is \*, and {{ "{{ this }}" }} is no field.
