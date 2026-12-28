# Builds the heater protections that are injected into the stock firmware.
# Needs arm-none-eabi-gcc. After `make`, run: python ../scripts/pack_heater.py <stock t90.atk>
CC=arm-none-eabi-gcc
LD=arm-none-eabi-ld
CFLAGS=-mcpu=cortex-m4 -mthumb -mfloat-abi=hard -mfpu=fpv4-sp-d16 -Os -ffreestanding -fno-math-errno \
       -nostdlib -fno-builtin -ffunction-sections -Wall -Wextra

protect.elf: protect.o fw.o link.ld
	$(LD) -T link.ld -Map protect.map -o $@ protect.o fw.o
	arm-none-eabi-size -A $@

protect.o: protect.c
	$(CC) $(CFLAGS) -c $< -o $@

fw.o: fw.S
	$(CC) $(CFLAGS) -c $< -o $@

clean:
	rm -f *.o *.elf *.map
.PHONY: clean
