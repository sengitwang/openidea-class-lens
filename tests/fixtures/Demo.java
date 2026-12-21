package com.example.demo;

import java.io.IOException;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.util.ArrayList;
import java.util.List;

/**
 * A sample class that exercises the parts of the class file format ClassLens
 * reads: generics, annotations, exceptions, lambdas, enums and inner classes.
 */
public class Demo<T extends Number> implements Runnable, Comparable<Demo<T>> {

    public static final String CONSTANT = "hello-classlens";
    private static final long serialVersionUID = 1L;
    private final List<T> items = new ArrayList<>();
    protected int counter;

    public Demo() {
        this.counter = 0;
    }

    @Override
    public void run() {
        try {
            compute(counter);
        } catch (IOException e) {
            counter = -1;
        } finally {
            counter++;
        }
    }

    @Marker(value = "sample", count = 3)
    public int compute(int value) throws IOException {
        int sum = 0;
        for (int i = 0; i < items.size(); i++) {
            sum += items.get(i).intValue();
        }
        if (value < 0) {
            throw new IOException("negative: " + value);
        }
        return sum;
    }

    @Override
    public int compareTo(Demo<T> other) {
        return Integer.compare(counter, other.counter);
    }

    public Runnable lambda() {
        return () -> counter++;
    }

    @Retention(RetentionPolicy.RUNTIME)
    public @interface Marker {
        String value() default "";

        int count() default 0;
    }

    public enum Kind {
        ALPHA,
        BETA
    }

    public static class Inner {
        int innerField;

        int innerMethod() {
            return innerField * 2;
        }
    }
}
